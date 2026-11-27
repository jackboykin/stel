#!/bin/sh
# Captures what zink hands a Vulkan driver under a desktop: a kwin_wayland
# on its virtual backend (offscreen through gbm on the render node, no
# window and no input from the running session), gl through zink over
# radv, effects on, plasmashell and a few clients inside, a scripted tour
# of the effects. Its wayland socket, config, data, cache and session bus
# are private, so a live user at the desktop neither reaches it nor is
# touched by it.
#   [ZINK_EXTRA=noshobj] diff/zink/capture.sh <out dir> [gfxr]
# Writes <out>/kwin/dumpNN.spv and <out>/plasma/dumpNN.spv (ZINK_DEBUG=spirv
# dumps every module in the process's working directory); with gfxr, also
# a gfxreconstruct capture of each process.
set -eu
out=$(realpath -m "$1")
here=$(dirname "$(realpath "$0")")
K=$(command -v kwin_wayland)
G=${GFXRECONSTRUCT:?run inside nix develop}
rm -rf "$out"
mkdir -p "$out/kwin" "$out/plasma" "$out/home/config" "$out/home/data" \
  "$out/home/cache" "$out/home/state"
cp "$here/kwinrc" "$out/home/config/kwinrc"
export XDG_CONFIG_HOME="$out/home/config" XDG_DATA_HOME="$out/home/data" \
  XDG_CACHE_HOME="$out/home/cache" XDG_STATE_HOME="$out/home/state"
export STEL_NEST_OUT="$out" MESA_LOADER_DRIVER_OVERRIDE=zink ZINK_DEBUG=spirv${ZINK_EXTRA:+,$ZINK_EXTRA} MESA_SHADER_CACHE_DISABLE=1
if [ "${2:-}" = gfxr ]; then
  export VK_LAYER_PATH=$G/share/vulkan/explicit_layer.d \
    VK_INSTANCE_LAYERS=VK_LAYER_LUNARG_gfxreconstruct \
    GFXRECON_CAPTURE_FILE_TIMESTAMP=false
fi
cd "$out/kwin"
GFXRECON_CAPTURE_FILE="$out/kwin.gfxr" dbus-run-session -- \
  env -u WAYLAND_DISPLAY -u DISPLAY "$K" --virtual --socket stel-nest-$$ \
  --width 1600 --height 1000 --exit-with-session "$here/tour.sh" \
  > "$out/kwin.log" 2>&1
# Services the private bus activated outlive it; end them by their marker.
for p in $(pgrep -u "$(id -u)"); do
  tr '\0' '\n' < /proc/$p/environ 2> /dev/null | grep -qx "STEL_NEST_OUT=$out" && kill $p
done
true
