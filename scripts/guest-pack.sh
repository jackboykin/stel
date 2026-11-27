#!/usr/bin/env bash
# Packs a guest for scripts/guest.sh into one directory: the kernel image, an
# initramfs holding busybox, the guest's init and stages, stel.ko, the amdgpu
# firmware, and (when built) stel-drm, libstel_drm.so, stel-vk-check and
# libvulkan.so.1 with their shared libraries, and gles-check with mesa's egl.
#
#   scripts/guest-pack.sh <dir> <kernel image> <stel.ko>
#
# The module must be built against that same kernel. FW_DIR overrides where
# the firmware is read from, MESA_DIR where mesa is (the system's by default).
set -euo pipefail
dir=$1 kernel=$2 module=$3
fw=${FW_DIR:-/run/current-system/firmware/amdgpu}
mesa=${MESA_DIR:-/run/opengl-driver}
repo=$(readlink -f "$(dirname "$0")/..")
mkdir -p "$dir"
nix build "$repo#guest" -o "$dir/tools"
root=$(mktemp -d)
chmod 755 "$root"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,etc,lib/firmware/amdgpu,proc,sys,dev,tmp}
cp "$dir/tools/bin/busybox" "$root/bin/"
cp "$repo/scripts/guest/init" "$root/init"
cp "$repo/scripts/guest/with-stel" "$root/bin/"
cp -r "$repo/scripts/guest/stage" "$root/"
cp "$module" "$root/stel.ko"
# Some entries link into the store, which the guest has none of: copy what they point to.
cp -L "$fw"/* "$root/lib/firmware/amdgpu/"

copy_elf_deps() {
  local bin=$1 dep real
  while read -r dep; do
    [ -e "$dep" ] || continue
    mkdir -p "$root$(dirname "$dep")"
    [ -e "$root$dep" ] || cp -L "$dep" "$root$dep"
    real=$(readlink -f "$dep")
    if [ "$real" != "$dep" ] && [ -e "$real" ]; then
      mkdir -p "$root$(dirname "$real")"
      [ -e "$root$real" ] || cp -L "$real" "$root$real"
    fi
  done < <(ldd "$bin" 2>/dev/null | grep -oE '/[^ ]+' | sort -u)
}

if [ -x "$repo/target/release/stel-drm" ]; then
  cp "$repo/target/release/stel-drm" "$root/bin/stel-drm"
  copy_elf_deps "$repo/target/release/stel-drm"
fi
if [ -f "$repo/target/release/libstel_drm.so" ] && [ -x "$repo/target/release/stel-vk-check" ]; then
  cp "$repo/target/release/libstel_drm.so" "$root/lib/libstel_drm.so"
  cp "$repo/target/release/stel-vk-check" "$root/bin/stel-vk-check"
  cp -L "$dir/tools/lib/libvulkan.so.1" "$root/lib/libvulkan.so.1"
  copy_elf_deps "$repo/target/release/libstel_drm.so"
  copy_elf_deps "$repo/target/release/stel-vk-check"
  copy_elf_deps "$dir/tools/lib/libvulkan.so.1"
  cat > "$root/etc/stel_icd.json" <<'EOF'
{
    "file_format_version": "1.0.0",
    "ICD": {
        "library_path": "/lib/libstel_drm.so",
        "api_version": "1.1.0"
    }
}
EOF
  if [ -x "$repo/target/gles-check" ]; then
    # glvnd's libEGL finds mesa through the vendor file; zink loads libvulkan.so.1 itself.
    egl=$(readlink -f "$mesa/lib/libEGL_mesa.so.0")
    cp "$repo/target/gles-check" "$root/bin/gles-check"
    copy_elf_deps "$repo/target/gles-check"
    mkdir -p "$root$(dirname "$egl")"
    cp "$egl" "$root$egl"
    copy_elf_deps "$egl"
    cat > "$root/etc/egl_mesa.json" <<EOF
{
    "file_format_version": "1.0.0",
    "ICD": { "library_path": "$egl" }
}
EOF
  fi
fi

(cd "$root" && find . | "$dir/tools/bin/busybox" cpio -o -H newc -R 0:0) > "$dir/initrd"
ln -sfn "$(readlink -f "$kernel")" "$dir/bzImage"
