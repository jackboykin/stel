#!/usr/bin/env bash
# Boots a packed guest (scripts/guest-pack.sh) on q35 with ovmf, runs one
# stage from scripts/guest/stage, and exits with the stage's status. The
# host's nix store is shared read-only for the guest to mount, and a
# directory beside the log (<log without its extension>.d) writable for what
# the stage keeps. The serial console, carrying the firmware, the kernel and
# the stage, goes to the log file.
#
#   scripts/guest.sh <dir> <stage> <log> [pci address]
#
# Given a pci address the card is passed through, so this runs as the payload
# of vfio-run.sh, which binds it and bounds the run:
#   scripts/vfio-run.sh scripts/guest.sh <dir> load <log> 0000:03:00.0
# Without one the caller bounds it:
#   timeout 300 scripts/guest.sh <dir> load <log>
# A warning is a panic, and dma debugging reports on stel alone: udmabuf maps
# for its own device segments longer than that device claims to support.
# GUEST_ENV adds name=value words to the kernel command line, which reach
# the stage as its environment (MESA_DEBUG=1, say); through vfio-run.sh, set
# it in the payload (scripts/vfio-run.sh env GUEST_ENV=... scripts/guest.sh ...).
set -euo pipefail
dir=$1 stage=$2 log=$3 pci=${4:-}
out=${log%.*}.d
mkdir -p "$out"
vars=$(mktemp)
trap 'rm -f "$vars"' EXIT
cp "$dir/tools/share/OVMF_VARS.fd" "$vars"
chmod u+w "$vars"
card=()
if [[ -n $pci ]]; then
  # Behind a root port the card is a pcie endpoint, as on the host.
  card=(-device pcie-root-port,id=rp,chassis=1 -device "vfio-pci,host=$pci,bus=rp")
fi
# The 64-bit pci window must hold the card's whole vram bar (16 GiB on a 9070 xt).
"$dir/tools/bin/qemu-system-x86_64" \
  -machine q35,accel=kvm -cpu host -smp 4 -m 4G \
  -nodefaults -vga none -display none -no-reboot \
  -drive if=pflash,format=raw,readonly=on,file="$dir/tools/share/OVMF_CODE.fd" \
  -drive if=pflash,format=raw,file="$vars" \
  -fw_cfg name=opt/ovmf/X-PciMmio64Mb,string=65536 \
  -virtfs local,path=/nix/store,mount_tag=store,security_model=none,readonly=on \
  -virtfs local,path="$out",mount_tag=out,security_model=none \
  -kernel "$dir/bzImage" -initrd "$dir/initrd" \
  -append "console=ttyS0,115200 ignore_loglevel panic=-1 oops=panic panic_on_warn=1 dma_debug_driver=stel stel_stage=$stage ${GUEST_ENV:-}" \
  -serial "file:$log" \
  "${card[@]}"
rc=$(grep -ao 'stel-guest: rc [0-9]*' "$log" | tail -1 | cut -d' ' -f3)
echo "guest stage $stage rc ${rc:-none} (log $log)"
exit "${rc:-1}"
