#!/usr/bin/env bash
# Packs a guest for scripts/guest.sh into one directory: the kernel image and
# an initramfs holding busybox, the guest's init and stages, the modules that
# mount the host's nix store over 9p, stel.ko, wl-fill, glmark2, regs-read, and (when built) stel-drm,
# libstel_drm.so, stel-vk-check, stel-conform and gles-check. Everything else the guest
# runs, firmware and shared libraries and mesa, it reads from the host's store:
# the flake's own system for guests (guest-system, plasma's) stands where
# nixos puts a system and its graphics drivers, so a program of it (kwin)
# finds what it would there, whatever system the host booted.
#
#   scripts/guest-pack.sh <dir> [<kernel image> <kernel modules dir> <stel.ko>]
#
# By default the kernel is the flake's guest kernel, which has the checks
# with-stel reads, and the module this tree's, built against it. A module
# given must be built against the kernel given, whose modules dir is its
# lib/modules/<version>. FW_DIR overrides where the firmware is read from,
# MESA_DIR where mesa is (the guest system's by default).
set -euo pipefail
mkdir -p "$1"
dir=$(readlink -f "$1")
repo=$(readlink -f "$(dirname "$0")/..")
sys=$(nice nix build "$repo#guest-system" --no-link --print-out-paths)
fw=$(readlink -f "${FW_DIR:-$sys/firmware/amdgpu}")
mesa=$(readlink -f "${MESA_DIR:-$sys/opengl-driver}")
if [[ $# -gt 1 ]]; then
  kernel=$2 kmods=$3 module=$4
else
  built() { nice nix build "$repo#$1" --no-link --print-out-paths; }
  kernel=$(built guest-kernel)/bzImage
  kmods=$(built guest-kernel.modules)/lib/modules
  built=$(built guest-module)
  module=$(find "$built/lib/modules" -name stel.ko -o -name stel.ko.zst)
fi
nix build "$repo#guest" -o "$dir/tools"
root=$(mktemp -d)
chmod 755 "$root"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,etc,lib/firmware,lib/store,nix/store,proc,run,share,sys,dev,tmp}
cp "$dir/tools/bin/busybox" "$root/bin/"
cp "$repo/scripts/guest/init" "$root/init"
cp "$repo/scripts/guest/with-stel" "$root/bin/"
for t in bin/wl-fill bin/glmark2-es2-wayland bin/regs-read share/dcn_4_1_0_offset.h; do
  ln -s "$(readlink -f "$dir/tools/$t")" "$root/$t"
done
cp -r "$repo/scripts/guest/stage" "$root/"
# busybox's insmod reads no zstd; a module not compressed passes through.
zstd -dcf "$module" > "$root/stel.ko"
ln -s "$fw" "$root/lib/firmware/amdgpu"
ln -s "$sys" "$root/run/current-system"
ln -s "$mesa" "$root/run/opengl-driver"
for p in fonts dbus-1; do
  ln -s "$(readlink -f "$sys/etc/$p")" "$root/etc/$p"
done
echo "root:x:0:0:root:/tmp/home:/bin/sh" > "$root/etc/passwd"
echo "root:x:0:" > "$root/etc/group"
# d-bus clients abort without one.
echo 7374656c2d67756573742d6d61636869 > "$root/etc/machine-id"
# What mounts the store, numbered in the order init loads them. One with no
# file of its name is built into the kernel.
n=0
for m in virtio_ring virtio virtio_pci_legacy_dev virtio_pci_modern_dev virtio_pci netfs 9pnet \
  9pnet_virtio 9p; do
  f=$(find "$kmods" -name "$m.ko*" | head -1)
  [[ -n $f ]] || continue
  zstd -dcf "$f" > "$root/lib/store/$n-$m.ko"
  n=$((n + 1))
done

if [ -x "$repo/target/release/stel-drm" ]; then
  cp "$repo/target/release/stel-drm" "$root/bin/stel-drm"
fi
if [ -f "$repo/target/release/libstel_drm.so" ] && [ -x "$repo/target/release/stel-vk-check" ]; then
  cp "$repo/target/release/libstel_drm.so" "$root/lib/libstel_drm.so"
  cp "$repo/target/release/stel-vk-check" "$root/bin/stel-vk-check"
  if [ -x "$repo/target/release/stel-conform" ]; then
    cp "$repo/target/release/stel-conform" "$root/bin/stel-conform"
  fi
  ln -s "$(readlink -f "$dir/tools/lib/libvulkan.so.1")" "$root/lib/libvulkan.so.1"
  cat > "$root/etc/stel_icd.json" << 'JSON'
{
    "file_format_version": "1.0.0",
    "ICD": {
        "library_path": "/lib/libstel_drm.so",
        "api_version": "1.1.0"
    }
}
JSON
  if [ -x "$repo/target/gles-check" ]; then
    # glvnd's libEGL finds mesa through the vendor file; zink loads libvulkan.so.1 itself.
    cp "$repo/target/gles-check" "$root/bin/gles-check"
    cat > "$root/etc/egl_mesa.json" << JSON
{
    "file_format_version": "1.0.0",
    "ICD": { "library_path": "$(readlink -f "$mesa/lib/libEGL_mesa.so.0")" }
}
JSON
  fi
fi

(cd "$root" && find . | "$dir/tools/bin/busybox" cpio -o -H newc -R 0:0) > "$dir/initrd"
ln -sfn "$(readlink -f "$kernel")" "$dir/bzImage"
