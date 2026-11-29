#!/usr/bin/env bash
# The root half of scripts/vfio-run.sh: lends the card at PCI_ADDR (by default
# 0000:03:00.0, an RX 9070 XT) to vfio-pci, and takes it back.
#
#   vfio-lend.sh lend <user>   binds vfio-pci and gives <user> the card's vfio group
#   vfio-lend.sh restore       gives the card back to the driver that held it
#
# A system unit runs both from a pinned copy of this file, around a payload
# that runs as the user, so nothing a caller writes runs as root. The unit
# kills the payload before it restores, and restores however the lending or
# the payload ended: a hangup, a failed write or a timeout cannot leave the
# only display dark.
#
# Lending refuses if any process holds this card's /dev/dri nodes, or if the
# sibling audio function (0000:03:00.1) is absent or on vfio-pci (which would
# let vfio-pci trigger a secondary bus reset on close). It loads vfio-pci with
# `disable_idle_d3=1` (and verifies the module param) so the GPU is never
# runtime-suspended to D3hot while idle, clears `reset_method`, detaches bound
# VT consoles, and unbinds the card's driver (amdgpu, or stel).
#
# Restoring never stops midway. It unbinds vfio-pci, checks the LIVE PCI config
# space vendor ID (0x1002) before it rebinds the driver, and reattaches the VT
# consoles.

set -euo pipefail

PCI_ADDR="${PCI_ADDR:-0000:03:00.0}"
DEV_SYS="/sys/bus/pci/devices/${PCI_ADDR}"
# What lending changed, for restoring to undo: root's alone.
STATE=/run/stel-vfio-lend

log() {
  printf '[vfio-lend] %s\n' "$*" >&2
}

# Read LIVE 16-bit PCI vendor ID directly from config space offset 0x00.
# Unlike ${DEV_SYS}/vendor (cached at enumeration), reading ${DEV_SYS}/config
# performs a real PCIe config cycle and returns `ffff` on a wedged card.
read_live_vendor_id() {
  if [[ ! -r "${DEV_SYS}/config" ]]; then
    echo "unreadable"
    return 0
  fi
  od -An -tx2 -N2 "${DEV_SYS}/config" 2> /dev/null | tr -d '[:space:]' || echo "error"
}

current_driver() {
  [[ -L "${DEV_SYS}/driver" ]] && basename "$(readlink -f "${DEV_SYS}/driver")"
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
    target="$(readlink "$fd" 2> /dev/null || true)"
    [[ -z "$target" ]] && continue
    for node in "${nodes[@]}"; do
      if [[ "$target" == "$node" ]]; then
        pid="${fd#/proc/}"
        pid="${pid%%/*}"
        comm="$(cat "/proc/${pid}/comm" 2> /dev/null || echo "?")"
        holders+=("pid=${pid} (${comm}) -> ${node}")
      fi
    done
  done

  if [[ ${#holders[@]} -gt 0 ]]; then
    log "ERROR: refusing to unbind the card's driver while processes hold this GPU's DRM nodes:"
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
  cur="$(tr -d '[:space:]' < "$param" 2> /dev/null || echo "")"
  if [[ "$cur" != "Y" && "$cur" != "1" ]]; then
    log "setting ${param}=1 (was '${cur}')"
    echo 1 > "$param"
    cur="$(tr -d '[:space:]' < "$param" 2> /dev/null || echo "")"
    if [[ "$cur" != "Y" && "$cur" != "1" ]]; then
      log "ERROR: failed to enable vfio-pci disable_idle_d3 (still '${cur}')"
      exit 1
    fi
  fi
  log "vfio-pci disable_idle_d3=${cur} confirmed"
}

lend() {
  local user=$1 driver vt

  if [[ ! -d "$DEV_SYS" ]]; then
    log "ERROR: PCI device $PCI_ADDR not found under /sys/bus/pci/devices"
    exit 1
  fi
  # Preflight safety guards, before touching any driver or console.
  check_drm_holders
  check_sibling_bus_reset_guard
  local vendor
  vendor="$(read_live_vendor_id)"
  if [[ "$vendor" != "1002" ]]; then
    log "ERROR: live PCI config vendor ID is '0x${vendor}' (expected 0x1002); aborting."
    exit 1
  fi

  # From here on there is something to restore. The driver the card is given
  # back to is amdgpu, or stel where it holds the card from boot; vfio-pci
  # and nothing leave it unbound.
  driver="$(current_driver || true)"
  mkdir -m 700 "$STATE"
  echo "$driver" > "$STATE/driver"
  : > "$STATE/vtcons"

  ensure_vfio_disable_idle_d3
  # Cleared so vfio-pci does not reset the card on open, and not put back: navi
  # 48 offers only a bus reset, which its sibling function rules out, so the
  # `bus` it reads at boot cannot be written again.
  if [[ -w "${DEV_SYS}/reset_method" ]]; then
    log "clearing reset_method on ${PCI_ADDR}"
    echo "" > "${DEV_SYS}/reset_method"
  fi

  if [[ "$driver" == "amdgpu" || "$driver" == "stel" ]]; then
    for vt in /sys/class/vtconsole/vtcon*; do
      [[ -w "$vt/bind" ]] || continue
      if [[ "$(cat "$vt/bind" 2> /dev/null || echo 0)" == "1" ]]; then
        log "detaching $(basename "$vt")"
        basename "$vt" >> "$STATE/vtcons"
        echo 0 > "$vt/bind"
      fi
    done
  fi

  if [[ -n "$driver" && "$driver" != "vfio-pci" ]]; then
    log "unbinding ${driver} from ${PCI_ADDR}"
    echo "$PCI_ADDR" > "${DEV_SYS}/driver/unbind"
  fi
  echo "vfio-pci" > "${DEV_SYS}/driver_override"
  if [[ ! -L "${DEV_SYS}/driver" ]]; then
    log "binding vfio-pci to ${PCI_ADDR}"
    echo "$PCI_ADDR" > /sys/bus/pci/drivers/vfio-pci/bind
  fi

  chown "$user" "/dev/vfio/$(basename "$(readlink -f "${DEV_SYS}/iommu_group")")"
}

reattach_vtconsoles() {
  local vt n
  [[ -s "$STATE/vtcons" ]] || return
  # Binding fbcon with no framebuffer registered oopses in fbcon_cursor
  # while holding the console lock (seen on 7.3.6), which wedges every
  # tty until reboot. amdgpu registers no framebuffer when it finds no
  # lit crtc, as with the monitor off, so wait for one and skip if none.
  for n in 1 2 3 4 5 6 7 8 9 10; do
    compgen -G '/sys/class/graphics/fb[0-9]*' > /dev/null && break
    sleep 0.5
  done
  if ! compgen -G '/sys/class/graphics/fb[0-9]*' > /dev/null; then
    log "no framebuffer registered; leaving vt consoles detached"
    return
  fi
  while read -r vt; do
    [[ "$vt" =~ ^vtcon[0-9]+$ ]] || continue
    log "reattaching ${vt}"
    echo 1 > "/sys/class/vtconsole/${vt}/bind" 2> /dev/null || log "WARNING: failed to reattach ${vt}"
  done < "$STATE/vtcons"
}

restore() {
  # Never abort midway through restoration under any circumstance.
  set +e
  set +u
  # Lending refused before it changed anything.
  [[ -d "$STATE" ]] || return 0

  local driver
  driver="$(cat "$STATE/driver")"
  [[ "$driver" == "amdgpu" || "$driver" == "stel" ]] || driver=""

  if [[ "$(current_driver)" == "vfio-pci" ]]; then
    log "unbinding vfio-pci from ${PCI_ADDR}"
    echo "$PCI_ADDR" > /sys/bus/pci/drivers/vfio-pci/unbind || log "WARNING: vfio-pci unbind failed"
  fi
  if [[ -w "${DEV_SYS}/driver_override" ]]; then
    echo "" > "${DEV_SYS}/driver_override" || log "WARNING: clearing driver_override failed"
  fi

  local live_vendor
  live_vendor="$(read_live_vendor_id)"
  if [[ "$live_vendor" != "1002" ]]; then
    log "WARNING: live PCI config vendor ID is '0x${live_vendor}' (expected 0x1002); refusing to rebind ${driver:-a driver} to avoid kernel hang. Cold power-off required."
  elif [[ -n "$driver" ]]; then
    log "live vendor ID is 0x1002; rebinding ${driver} to ${PCI_ADDR} (it mode1-resets if sOS is alive)"
    echo "$PCI_ADDR" > "/sys/bus/pci/drivers/${driver}/bind" || log "WARNING: ${driver} bind failed; still reattaching VT consoles"
  else
    log "live vendor ID is 0x1002; no driver to give the card back to, leaving it unbound"
  fi

  reattach_vtconsoles
  rm -rf "$STATE"
}

case "${1:-}" in
lend) lend "${2:?the user the card is lent to}" ;;
restore) restore ;;
*)
  echo "Usage: $0 lend <user> | restore" >&2
  exit 2
  ;;
esac
