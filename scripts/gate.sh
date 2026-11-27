#!/bin/sh
# The gate, from the repository root inside `nix develop`:  scripts/gate.sh [reference dir]
# One line per step, each step's output under target/gate/, nonzero exit if any step failed.
# The reference dir holds the pinned linux, mesa and Vulkan-Headers trees the extractors read.
R=${1:-$HOME/.cache/stel/ref}
O=target/gate
mkdir -p $O
bad=0
step() {
  name=$1; shift
  if "$@" > $O/$name.log 2>&1; then echo "ok    $name"; else echo "FAIL  $name ($O/$name.log)"; bad=1; fi
}
step fmt cargo fmt --all --check
step clippy nice cargo clippy --workspace --all-targets -- -D warnings
step test nice cargo test --workspace
# A workspace build turns the core's `mock` feature on for every crate, and with it std.
# Built alone the core has no features, so this is the build that proves it is no_std.
step core-no-std nice cargo build -p stel-core
step extract-regs python3 tools/extract-regs/extract.py --linux $R/linux-v7.3 --check
step extract-mesa python3 tools/extract-mesa/extract.py --mesa $R/mesa --check
step extract-vk python3 tools/extract-vk/extract.py --headers $R/Vulkan-Headers --check
step discovery sh -c "cc -std=c11 -Wall -Werror -I $R/linux-v7.3/drivers/gpu/drm/amd/include -o $O/discovery core/testdata/navi48-discovery.c && $O/discovery | cmp - core/testdata/navi48-discovery.bin"
exit $bad
