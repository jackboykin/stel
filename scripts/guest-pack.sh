#!/usr/bin/env bash
# Packs a guest for scripts/guest.sh into one directory: the kernel image, an
# initramfs holding busybox, the guest's init and stages, stel.ko and the
# amdgpu firmware, and the pinned qemu and ovmf.
#
#   scripts/guest-pack.sh <dir> <kernel image> <stel.ko>
#
# The module must be built against that same kernel. FW_DIR overrides where
# the firmware is read from.
set -euo pipefail
dir=$1 kernel=$2 module=$3
fw=${FW_DIR:-/run/current-system/firmware/amdgpu}
repo=$(readlink -f "$(dirname "$0")/..")
mkdir -p "$dir"
nix build "$repo#guest" -o "$dir/tools"
root=$(mktemp -d)
chmod 755 "$root"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,proc,sys,dev,lib/firmware/amdgpu}
cp "$dir/tools/bin/busybox" "$root/bin/"
cp "$repo/scripts/guest/init" "$root/init"
cp -r "$repo/scripts/guest/stage" "$root/"
cp "$module" "$root/stel.ko"
# Some entries link into the store, which the guest has none of: copy what they point to.
cp -L "$fw"/* "$root/lib/firmware/amdgpu/"
(cd "$root" && find . | "$dir/tools/bin/busybox" cpio -o -H newc -R 0:0) > "$dir/initrd"
ln -sfn "$(readlink -f "$kernel")" "$dir/bzImage"
