#!/bin/sh
# The whole differential pass: build, generate corpora, compile under stel
# without the card, run radv twice (its own determinism is the harness's
# check), run stel on the card once through vfio-run.sh, compare.
#   diff/run.sh <run name, e.g. d3>     (from the repository root)
set -eu
name=$1
repo=$(pwd)
D=$HOME/.cache/stel/diff
L=${VULKAN_LOADER:?run inside nix develop}
RADV=/run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json
nice cargo build --release -p stel-diff -p stel-vfio
python3 -I diff/synth/gen.py --check ./target/release/stel-diff "$D/synth" > /dev/null
python3 -I diff/synth/reduce.py "$D/reduce" > /dev/null
./target/release/stel-diff check "$D/reduce/spv" > /dev/null
[ -d $D/llama/spv ] || sh diff/llama/gen.sh
sets="$D/synth/spv $D/reduce/spv $D/llama/run"
for s in $sets; do ./target/release/stel-diff compile "$s"; done > $D/$name-compile.txt
for r in radv radv2; do
  rm -rf $D/$name-$r
  ./target/release/stel-diff run --loader $L --icd $RADV --out $D/$name-$r $sets > /dev/null 2>&1
done
sudo env WATCHDOG_SECS=600 STEL_VFIO_LOG=$D/$name-payload.log \
  scripts/vfio-run.sh ./target/release/stel-diff run --loader $L \
  --icd "$repo/hosts/vfio/stel_icd.json" --out $D/$name-stel --skip-done --timeout-ms 2000 $sets
./target/release/stel-diff compare $D/$name-radv $D/$name-radv2 $sets | tail -1
./target/release/stel-diff compare $D/$name-radv $D/$name-stel $sets > $D/$name-compare.txt
tail -1 $D/$name-compare.txt
