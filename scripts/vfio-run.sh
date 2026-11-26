#!/usr/bin/env bash
# Safe VFIO runner for the card at PCI_ADDR (by default 0000:03:00.0, an RX 9070 XT).
#
# Designed so an SSH disconnect, terminal hangup, failed write, or payload
# timeout cannot abandon card restoration and leave the only display dark:
#   - By default re-executes itself detached via `systemd-run` with all output
#     appended to a persistent log file (`STEL_VFIO_LOG`, default under /tmp).
#   - Refuses to start if any process holds this card's /dev/dri nodes, or if
#     the sibling audio function (0000:03:00.1) is absent or on vfio-pci
#     (which would let vfio-pci trigger a secondary bus reset on close).
#   - Loads vfio-pci with `disable_idle_d3=1` (and verifies the module param)
#     so the GPU is never runtime-suspended to D3hot while idle.
#   - Saves and clears `reset_method`, detaches bound VT consoles, unbinds
#     amdgpu, binds vfio-pci, and runs the payload under a watchdog.
#   - EXIT trap disables `set -e`/`set -u`, logs solely to the persistent log
#     file, unbinds vfio-pci, restores `reset_method`, checks LIVE PCI config
#     space vendor ID (0x1002), rebinds amdgpu by default (opt-out with
#     NO_REBIND_ON_TIMEOUT=1 for watchdog/SIGKILL), and reattaches VT consoles.
#
# Usage:
#   sudo ./scripts/vfio-run.sh --noop
#   sudo ./scripts/vfio-run.sh ./target/release/stel-vfio
#   NO_REBIND_ON_TIMEOUT=1 sudo ./scripts/vfio-run.sh ./target/release/stel-vfio

set -euo pipefail

PCI_ADDR="${PCI_ADDR:-0000:03:00.0}"
WATCHDOG_SECS="${WATCHDOG_SECS:-60}"
NO_REBIND_ON_TIMEOUT="${NO_REBIND_ON_TIMEOUT:-0}"
STEL_VFIO_NO_DETACH="${STEL_VFIO_NO_DETACH:-0}"
DEV_SYS="/sys/bus/pci/devices/${PCI_ADDR}"

if [[ $# -lt 1 ]]; then
    echo "Usage: $0 [--noop | <command> [args...]]" >&2
    exit 2
fi

if [[ ! -d "$DEV_SYS" ]]; then
    echo "error: PCI device $PCI_ADDR not found under /sys/bus/pci/devices" >&2
    exit 1
fi

# Re-execute detached under systemd-run so an SSH/VT hangup cannot kill the
# runner or cause EIO inside the restore trap. The outer wrapper tails the log
# and returns the unit's exit status, but if the caller disconnects, the unit
# runs to completion and restores amdgpu + VT consoles cleanly.
if [[ "${STEL_VFIO_DETACHED:-0}" != "1" && "$STEL_VFIO_NO_DETACH" != "1" ]] && command -v systemd-run >/dev/null 2>&1; then
    LOG_FILE="${STEL_VFIO_LOG:-/tmp/stel-vfio-run-$(date +%Y%m%d-%H%M%S)-$$.log}"
    UNIT="stel-vfio-$$"
    touch "$LOG_FILE"
    chmod 644 "$LOG_FILE"
    echo "[vfio-run] launching detached unit ${UNIT}.service (log: ${LOG_FILE})" >&2

    systemd-run \
        --quiet \
        --unit="$UNIT" \
        --service-type=exec \
        --working-directory="$(pwd)" \
        --property="StandardOutput=append:${LOG_FILE}" \
        --property="StandardError=append:${LOG_FILE}" \
        --setenv="PATH=${PATH}" \
        --setenv="STEL_VFIO_DETACHED=1" \
        --setenv="STEL_VFIO_LOG=${LOG_FILE}" \
        --setenv="PCI_ADDR=${PCI_ADDR}" \
        --setenv="WATCHDOG_SECS=${WATCHDOG_SECS}" \
        --setenv="NO_REBIND_ON_TIMEOUT=${NO_REBIND_ON_TIMEOUT}" \
        -- "$(readlink -f "$0")" "$@"

    # Follow the log until the unit finishes; ignore HUP so outer tail never
    # perturbs the detached unit.
    tail -n +1 -f "$LOG_FILE" &
    TAIL_PID=$!
    cleanup_tail() {
        kill "$TAIL_PID" 2>/dev/null || true
        wait "$TAIL_PID" 2>/dev/null || true
    }
    trap cleanup_tail EXIT

    while true; do
        state="$(systemctl show -p ActiveState --value "${UNIT}.service" 2>/dev/null || echo inactive)"
        if [[ "$state" != "activating" && "$state" != "active" && "$state" != "deactivating" ]]; then
            break
        fi
        sleep 0.2
    done
    sleep 0.2
    cleanup_tail
    trap - EXIT

    rc="$(systemctl show -p ExecMainStatus --value "${UNIT}.service" 2>/dev/null || echo 1)"
    systemctl reset-failed "${UNIT}.service" 2>/dev/null || true
    exit "${rc:-1}"
fi

LOG_FILE="${STEL_VFIO_LOG:-/tmp/stel-vfio-run-$(date +%Y%m%d-%H%M%S)-$$.log}"
touch "$LOG_FILE" 2>/dev/null || true

# Ignore SIGHUP inside the worker body so a controlling TTY closing never
# interrupts bring-up or restore.
trap '' HUP

log() {
    local ts
    ts="$(date '+%H:%M:%S' 2>/dev/null || echo '??:??:??')"
    printf '[vfio-run %s] %s\n' "$ts" "$*" >> "$LOG_FILE" 2>/dev/null || true
}

# Read LIVE 16-bit PCI vendor ID directly from config space offset 0x00.
# Unlike ${DEV_SYS}/vendor (cached at enumeration), reading ${DEV_SYS}/config
# performs a real PCIe config cycle and returns `ffff` on a wedged card.
read_live_vendor_id() {
    if [[ ! -r "${DEV_SYS}/config" ]]; then
        echo "unreadable"
        return 0
    fi
    od -An -tx2 -N2 "${DEV_SYS}/config" 2>/dev/null | tr -d '[:space:]' || echo "error"
}

check_drm_holders() {
    local -a nodes=()
    local entry base
    if [[ -d "${DEV_SYS}/drm" ]]; then
        for entry in "${DEV_SYS}/drm"/card* "${DEV_SYS}/drm"/renderD*; do
            [[ -e "$entry" ]] || continue
            base="$(basename "$entry")"
            nodes+=("/dev/dri/${base}")
        done
    fi
    [[ ${#nodes[@]} -eq 0 ]] && return 0

    local -a holders=()
    local fd target node pid comm
    for fd in /proc/[0-9]*/fd/*; do
        target="$(readlink "$fd" 2>/dev/null || true)"
        [[ -z "$target" ]] && continue
        for node in "${nodes[@]}"; do
            if [[ "$target" == "$node" ]]; then
                pid="${fd#/proc/}"
                pid="${pid%%/*}"
                comm="$(cat "/proc/${pid}/comm" 2>/dev/null || echo "?")"
                holders+=("pid=${pid} (${comm}) -> ${node}")
            fi
        done
    done

    if [[ ${#holders[@]} -gt 0 ]]; then
        log "ERROR: refusing to unbind amdgpu while processes hold this GPU's DRM nodes:"
        local h
        while IFS= read -r h; do
            log "  ${h}"
        done < <(printf '%s\n' "${holders[@]}" | sort -u)
        log "Stop the compositor/clients (switch to a VT with no desktop session) and retry."
        exit 1
    fi
}

# Assert a sibling function on the same PCI slot (e.g. 0000:03:00.1 audio)
# exists and is bound to a non-vfio driver. In vfio_pci_core.c:2430-2452,
# vfio_pci_dev_set_try_reset triggers a secondary bus reset on close whenever
# every function on the slot/bus belongs to vfio's device set; `reset_method`
# does NOT block that path.
check_sibling_bus_reset_guard() {
    local slot_prefix="${PCI_ADDR%.*}."
    local sib sib_name sib_drv found=0
    for sib in /sys/bus/pci/devices/"${slot_prefix}"*; do
        [[ -d "$sib" ]] || continue
        sib_name="$(basename "$sib")"
        [[ "$sib_name" == "$PCI_ADDR" ]] && continue
        found=1
        sib_drv=""
        if [[ -L "${sib}/driver" ]]; then
            sib_drv="$(basename "$(readlink -f "${sib}/driver")")"
        fi
        if [[ -z "$sib_drv" || "$sib_drv" == "vfio-pci" ]]; then
            log "ERROR: sibling function ${sib_name} has driver '${sib_drv:-none}'."
            log "vfio-pci will trigger a secondary bus reset on close unless a sibling stays on a non-vfio driver (e.g. snd_hda_intel)."
            exit 1
        fi
        log "bus-reset guard OK: sibling ${sib_name} bound to ${sib_drv}"
    done
    if [[ "$found" -eq 0 ]]; then
        log "ERROR: no sibling PCI function found under ${slot_prefix}* to prevent vfio-pci secondary bus reset on close."
        exit 1
    fi
}

ensure_vfio_disable_idle_d3() {
    if ! [[ -d /sys/module/vfio_pci ]]; then
        log "loading vfio-pci with disable_idle_d3=1"
        modprobe vfio-pci disable_idle_d3=1
    fi
    local param="/sys/module/vfio_pci/parameters/disable_idle_d3"
    if [[ ! -r "$param" ]]; then
        log "ERROR: ${param} missing; cannot prevent vfio-pci idle D3hot."
        exit 1
    fi
    local cur
    cur="$(tr -d '[:space:]' < "$param" 2>/dev/null || echo "")"
    if [[ "$cur" != "Y" && "$cur" != "1" ]]; then
        log "setting ${param}=1 (was '${cur}')"
        echo 1 > "$param"
        cur="$(tr -d '[:space:]' < "$param" 2>/dev/null || echo "")"
        if [[ "$cur" != "Y" && "$cur" != "1" ]]; then
            log "ERROR: failed to enable vfio-pci disable_idle_d3 (still '${cur}')"
            exit 1
        fi
    fi
    log "vfio-pci disable_idle_d3=${cur} confirmed"
}

WAS_AMDGPU=0
if [[ -L "${DEV_SYS}/driver" ]]; then
    CUR_DRV="$(basename "$(readlink -f "${DEV_SYS}/driver")")"
    if [[ "$CUR_DRV" == "amdgpu" ]]; then
        WAS_AMDGPU=1
    fi
fi

ORIG_RESET_METHOD=""
HAS_RESET_METHOD=0
if [[ -r "${DEV_SYS}/reset_method" ]]; then
    ORIG_RESET_METHOD="$(cat "${DEV_SYS}/reset_method" 2>/dev/null || true)"
    HAS_RESET_METHOD=1
fi

declare -a DETACHED_VTCONS=()
PAYLOAD_RC=0
PAYLOAD_STARTED=0

detach_vtconsoles() {
    local vt bind_file
    for vt in /sys/class/vtconsole/vtcon*; do
        bind_file="${vt}/bind"
        [[ -w "$bind_file" ]] || continue
        if [[ "$(cat "$bind_file" 2>/dev/null || echo 0)" == "1" ]]; then
            log "detaching $(basename "$vt")"
            echo 0 > "$bind_file"
            DETACHED_VTCONS+=("$bind_file")
        fi
    done
}

reattach_vtconsoles() {
    local bind_file n
    # Binding fbcon with no framebuffer registered oopses in fbcon_cursor
    # while holding the console lock (seen on 7.3.6), which wedges every
    # tty until reboot. amdgpu registers no framebuffer when it finds no
    # lit crtc, as with the monitor off, so wait for one and skip if none.
    for n in 1 2 3 4 5 6 7 8 9 10; do
        compgen -G '/sys/class/graphics/fb[0-9]*' >/dev/null && break
        sleep 0.5
    done
    if ! compgen -G '/sys/class/graphics/fb[0-9]*' >/dev/null; then
        log "no framebuffer registered; leaving vt consoles detached"
        return
    fi
    for bind_file in "${DETACHED_VTCONS[@]:-}"; do
        [[ -n "$bind_file" && -w "$bind_file" ]] || continue
        log "reattaching $(basename "$(dirname "$bind_file")")"
        echo 1 > "$bind_file" 2>/dev/null || log "WARNING: failed to reattach ${bind_file}"
    done
}

restore_card() {
    # Never abort midway through restoration under any circumstance.
    set +e
    set +u

    local cur_drv=""
    if [[ -L "${DEV_SYS}/driver" ]]; then
        cur_drv="$(basename "$(readlink -f "${DEV_SYS}/driver")" 2>/dev/null || true)"
    fi
    if [[ "$cur_drv" == "vfio-pci" ]]; then
        log "unbinding vfio-pci from ${PCI_ADDR}"
        echo "$PCI_ADDR" > /sys/bus/pci/drivers/vfio-pci/unbind 2>>"$LOG_FILE" || log "WARNING: vfio-pci unbind failed"
    fi
    if [[ -w "${DEV_SYS}/driver_override" ]]; then
        echo "" > "${DEV_SYS}/driver_override" 2>>"$LOG_FILE" || log "WARNING: clearing driver_override failed"
    fi

    # Restore original reset_method AFTER vfio-pci is unbound.
    if [[ "$HAS_RESET_METHOD" -eq 1 && -w "${DEV_SYS}/reset_method" ]]; then
        log "restoring reset_method='${ORIG_RESET_METHOD}' on ${PCI_ADDR}"
        echo "${ORIG_RESET_METHOD}" > "${DEV_SYS}/reset_method" 2>>"$LOG_FILE" || log "WARNING: restoring reset_method failed"
    fi

    local live_vendor
    live_vendor="$(read_live_vendor_id)"
    if [[ "$live_vendor" != "1002" ]]; then
        log "WARNING: live PCI config vendor ID is '0x${live_vendor}' (expected 0x1002); refusing to rebind amdgpu to avoid kernel hang. Cold power-off required."
        reattach_vtconsoles
        return 0
    fi

    if [[ "$PAYLOAD_STARTED" -eq 1 && ( "$PAYLOAD_RC" -eq 124 || "$PAYLOAD_RC" -eq 137 ) && "$NO_REBIND_ON_TIMEOUT" -eq 1 ]]; then
        log "WARNING: payload timed out or was killed (rc=${PAYLOAD_RC}) and NO_REBIND_ON_TIMEOUT=1; leaving amdgpu unbound."
        reattach_vtconsoles
        return 0
    fi

    if [[ "$WAS_AMDGPU" -eq 1 ]]; then
        if [[ "$PAYLOAD_STARTED" -eq 1 && "$PAYLOAD_RC" -ne 0 ]]; then
            log "payload exited rc=${PAYLOAD_RC}; live vendor is 0x1002, rebinding amdgpu (amdgpu will mode1-reset if sOS is alive)"
        else
            log "live vendor ID is 0x1002; rebinding amdgpu to ${PCI_ADDR}"
        fi
        if ! echo "$PCI_ADDR" > /sys/bus/pci/drivers/amdgpu/bind 2>>"$LOG_FILE"; then
            log "WARNING: amdgpu bind failed; still reattaching VT consoles"
        fi
    else
        log "live vendor ID is 0x1002; amdgpu was not originally bound, leaving unbound"
    fi

    reattach_vtconsoles
}

# Step 0: preflight safety guards (before touching any driver or console).
check_drm_holders
check_sibling_bus_reset_guard

INIT_VENDOR="$(read_live_vendor_id)"
if [[ "$INIT_VENDOR" != "1002" ]]; then
    log "ERROR: live PCI config vendor ID is '0x${INIT_VENDOR}' (expected 0x1002); aborting."
    exit 1
fi

trap restore_card EXIT

# Step 1: ensure vfio-pci never runtime-suspends idle GPU to D3hot, and clear
# reset_method so vfio-pci does not bus-reset on open.
ensure_vfio_disable_idle_d3
if [[ "$HAS_RESET_METHOD" -eq 1 && -w "${DEV_SYS}/reset_method" ]]; then
    log "clearing reset_method (was '${ORIG_RESET_METHOD}') on ${PCI_ADDR}"
    echo "" > "${DEV_SYS}/reset_method"
fi

# Step 2: detach VT consoles, unbind existing driver, bind vfio-pci.
if [[ "$WAS_AMDGPU" -eq 1 ]]; then
    detach_vtconsoles
fi

if [[ -L "${DEV_SYS}/driver" ]]; then
    CUR_DRV="$(basename "$(readlink -f "${DEV_SYS}/driver")")"
    if [[ "$CUR_DRV" != "vfio-pci" ]]; then
        log "unbinding ${CUR_DRV} from ${PCI_ADDR}"
        echo "$PCI_ADDR" > "${DEV_SYS}/driver/unbind"
    fi
fi

echo "vfio-pci" > "${DEV_SYS}/driver_override"
if [[ ! -L "${DEV_SYS}/driver" ]]; then
    log "binding vfio-pci to ${PCI_ADDR}"
    echo "$PCI_ADDR" > /sys/bus/pci/drivers/vfio-pci/bind
fi

# Step 3: run payload under watchdog (or an empty payload, to test only the bind cycle).
if [[ "$1" == "--noop" ]]; then
    log "--noop requested; sleeping 1s then restoring"
    sleep 1
else
    log "running payload with ${WATCHDOG_SECS}s watchdog: $*"
    PAYLOAD_STARTED=1
    set +e
    timeout --signal=TERM --kill-after=5 "${WATCHDOG_SECS}" "$@" >>"$LOG_FILE" 2>&1
    PAYLOAD_RC=$?
    set -e
    log "payload exited with rc=${PAYLOAD_RC}"
    exit "$PAYLOAD_RC"
fi
