#!/usr/bin/env bash
# The root half of scripts/vfio-run.sh: lends the card at PCI_ADDR to
# vfio-pci, and takes it back, through card.sh (CARD, by default beside this
# file).
#
#   vfio-lend.sh lend <user>   binds vfio-pci and gives <user> the card's vfio group
#   vfio-lend.sh restore       gives the card back to the driver that held it
#
# A system unit runs both from a pinned copy of this file, around a payload
# that runs as the user, so nothing a caller writes runs as root. The unit
# kills the payload before it restores, and restores however the lending or
# the payload ended: a hangup, a failed write or a timeout cannot leave the
# only display dark.

set -euo pipefail

PCI_ADDR="${PCI_ADDR:-0000:03:00.0}"
CARD="${CARD:-$(dirname "$0")/card.sh}"
DEV_SYS="/sys/bus/pci/devices/${PCI_ADDR}"
# What lending changed, for restoring to undo: root's alone.
STATE=/run/stel-vfio-lend

lend() {
  local user=$1
  mkdir -m 700 "$STATE"
  if [[ -L "${DEV_SYS}/driver" ]]; then
    basename "$(readlink -f "${DEV_SYS}/driver")" > "$STATE/driver"
  else
    echo none > "$STATE/driver"
  fi
  if ! "$BASH" "$CARD" bind vfio-pci; then
    rm -rf "$STATE"
    exit 1
  fi
  chown "$user" "/dev/vfio/$(basename "$(readlink -f "${DEV_SYS}/iommu_group")")"
}

restore() {
  # Lending refused before it changed anything.
  [[ -d "$STATE" ]] || return 0
  local driver
  driver="$(cat "$STATE/driver")"
  [[ "$driver" == "amdgpu" || "$driver" == "stel" ]] || driver=none
  "$BASH" "$CARD" bind "$driver" || "$BASH" "$CARD" bind none || true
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
