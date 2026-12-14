#!/usr/bin/env bash
# Moves the card at PCI_ADDR (by default 0000:03:00.0, an RX 9070 XT) from
# whatever driver holds it to another, as root:
#
#   card.sh bind amdgpu | stel | vfio-pci | none [--warm]
#
# It refuses while any process holds the card's /dev/dri nodes, and before
# vfio-pci, unless the sibling audio function (0000:03:00.1) stays on a
# driver of its own, since vfio-pci would reset the bus on close. It detaches
# the VT consoles from the card before unbinding and gives them back once a
# framebuffer is up again. It checks the LIVE PCI vendor ID before binding,
# and leaves a card that reads as 0xffff alone.
#
# `none` keeps the card unbound: its driver_override names no driver, so
# nothing that loads later takes it, as when a build of stel is insmodded by
# hand before `bind stel`.
#
# --warm has stel hand the card off, running and lit, for the next build of
# stel to take over without a reset.

set -euo pipefail

PCI_ADDR="${PCI_ADDR:-0000:03:00.0}"
DEV_SYS="/sys/bus/pci/devices/${PCI_ADDR}"

log() {
  printf '[card] %s\n' "$*" >&2
}

die() {
  log "ERROR: $*"
  exit 1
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
  if [[ -L "${DEV_SYS}/driver" ]]; then
    basename "$(readlink -f "${DEV_SYS}/driver")"
  fi
}

check_drm_holders() {
  local -a nodes=()
  local entry
  if [[ -d "${DEV_SYS}/drm" ]]; then
    for entry in "${DEV_SYS}/drm"/card* "${DEV_SYS}/drm"/renderD*; do
      [[ -e "$entry" ]] && nodes+=("/dev/dri/$(basename "$entry")")
    done
  fi
  [[ ${#nodes[@]} -eq 0 ]] && return 0

  local -a holders=()
  local fd target node pid
  for fd in /proc/[0-9]*/fd/*; do
    target="$(readlink "$fd" 2> /dev/null || true)"
    for node in "${nodes[@]}"; do
      if [[ "$target" == "$node" ]]; then
        pid="${fd#/proc/}"
        pid="${pid%%/*}"
        holders+=("pid=${pid} ($(cat "/proc/${pid}/comm" 2> /dev/null || echo "?")) -> ${node}")
      fi
    done
  done
  [[ ${#holders[@]} -eq 0 ]] && return 0

  log "ERROR: these processes hold the card's DRM nodes; stop them first:"
  printf '%s\n' "${holders[@]}" | sort -u | while IFS= read -r h; do log "  $h"; done
  exit 1
}

# In vfio_pci_core.c:2430-2452, vfio_pci_dev_set_try_reset triggers a
# secondary bus reset on close whenever every function on the slot belongs to
# vfio's device set; `reset_method` does NOT block that path. A sibling bound
# to a driver of its own (snd_hda_intel) keeps it out of the set.
check_sibling_bus_reset_guard() {
  local sib driver found=0
  for sib in /sys/bus/pci/devices/"${PCI_ADDR%.*}".*; do
    [[ "$(basename "$sib")" == "$PCI_ADDR" ]] && continue
    found=1
    driver=""
    [[ -L "${sib}/driver" ]] && driver="$(basename "$(readlink -f "${sib}/driver")")"
    if [[ -z "$driver" || "$driver" == "vfio-pci" ]]; then
      die "sibling $(basename "$sib") has driver '${driver:-none}', so vfio-pci would reset the bus on close"
    fi
  done
  [[ "$found" -eq 1 ]] || die "no sibling function keeps vfio-pci from resetting the bus on close"
}

# vfio-pci must never runtime-suspend the card to D3hot while it idles.
ensure_vfio_disable_idle_d3() {
  [[ -d /sys/module/vfio_pci ]] || modprobe vfio-pci disable_idle_d3=1
  local param=/sys/module/vfio_pci/parameters/disable_idle_d3
  [[ -w "$param" ]] || die "${param} missing; cannot keep vfio-pci from idling the card into D3hot"
  echo 1 > "$param"
  case "$(tr -d '[:space:]' < "$param")" in
  Y | 1) ;;
  *) die "vfio-pci's disable_idle_d3 would not stay on" ;;
  esac
}

framebuffer_consoles() {
  local vt
  for vt in /sys/class/vtconsole/vtcon*; do
    grep -q 'frame buffer' "$vt/name" 2> /dev/null && echo "$vt"
  done
}

detach_consoles() {
  local vt
  for vt in $(framebuffer_consoles); do
    if [[ "$(cat "$vt/bind")" == "1" ]]; then
      log "detaching $(basename "$vt")"
      echo 0 > "$vt/bind"
    fi
  done
}

# Binding fbcon with no framebuffer registered oopses in fbcon_cursor while
# holding the console lock (seen on 7.3.6), which wedges every tty until
# reboot. amdgpu registers no framebuffer when it finds no lit crtc, as with
# the monitor off, so wait for one and skip if none.
attach_consoles() {
  local vt
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    compgen -G '/sys/class/graphics/fb[0-9]*' > /dev/null && break
    sleep 0.5
  done
  if ! compgen -G '/sys/class/graphics/fb[0-9]*' > /dev/null; then
    log "no framebuffer registered; leaving the VT consoles detached"
    return
  fi
  for vt in $(framebuffer_consoles); do
    log "attaching $(basename "$vt")"
    echo 1 > "$vt/bind" || log "WARNING: could not attach $(basename "$vt")"
  done
}

bind() {
  local target=$1 warm=$2 from
  [[ -d "$DEV_SYS" ]] || die "no PCI device ${PCI_ADDR}"
  from="$(current_driver)"
  [[ "$from" == "$target" ]] && return 0
  [[ "$(read_live_vendor_id)" == "1002" ]] || die "live PCI vendor ID is not 0x1002; the card needs a cold power-off"

  check_drm_holders
  local handoff=/sys/module/stel/parameters/handoff
  if [[ -n "$warm" ]]; then
    [[ "$from" == "stel" ]] || die "only stel hands the card off; it is on '${from:-none}'"
    [[ -w "$handoff" ]] || die "this stel cannot hand the card off"
  fi
  if [[ "$target" == "vfio-pci" ]]; then
    check_sibling_bus_reset_guard
    ensure_vfio_disable_idle_d3
    # Cleared so vfio-pci does not reset the card on open, and not put back:
    # navi 48 offers only a bus reset, which its sibling function rules out,
    # so the `bus` it reads at boot cannot be written again.
    [[ -w "${DEV_SYS}/reset_method" ]] && echo "" > "${DEV_SYS}/reset_method"
  fi

  detach_consoles
  if [[ -n "$from" ]]; then
    log "unbinding ${from}${warm:+, handing the card off}"
    [[ -n "$warm" ]] && echo 1 > "$handoff"
    echo "$PCI_ADDR" > "${DEV_SYS}/driver/unbind"
    [[ -n "$warm" ]] && echo 0 > "$handoff"
  fi
  echo "$target" > "${DEV_SYS}/driver_override"
  if [[ "$target" != "none" ]]; then
    log "binding ${target}"
    [[ -d "/sys/bus/pci/drivers/${target}" ]] || modprobe "$target"
    [[ -L "${DEV_SYS}/driver" ]] || echo "$PCI_ADDR" > "/sys/bus/pci/drivers/${target}/bind"
  fi
  [[ "$target" == "amdgpu" || "$target" == "stel" ]] && attach_consoles
  [[ "$(current_driver)" == "${target/none/}" ]] || die "the card is on '$(current_driver)', not ${target}"
}

usage() {
  echo "Usage: $0 bind amdgpu | stel | vfio-pci | none [--warm]" >&2
  exit 2
}

[[ "${1:-}" == bind ]] || usage
case "${3:-}" in
"" | --warm) ;;
*) usage ;;
esac
case "${2:-}" in
amdgpu | stel | vfio-pci | none) bind "$2" "${3:-}" ;;
*) usage ;;
esac
