#!/bin/sh
# The whole differential pass: build, generate corpora, compile under stel
# without the card, simulate at both wave sizes, run radv twice (its own determinism is the harness's
# check), run stel on the card once through vfio-run.sh, compare. Each run
# starts after a rest (scripts/cool.sh; vfio-run.sh takes its own).
#   diff/run.sh <run name, e.g. d3>     (from the repository root)
set -eu
name=$1
repo=$(pwd)
C=$repo/target/diff/corpus
O=$repo/target/diff/run/$name
L=${VULKAN_LOADER:?run inside nix develop}
RADV=/run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json
# radv's compiler has taken 45 GB on one shader of the corpus, and the
# session with it: a runaway now ends alone.
capped="systemd-run --user --scope --quiet -p MemoryMax=12G -p MemorySwapMax=0"
nice cargo build --release -p stel-diff -p stel-vfio
python3 -I diff/synth/gen.py --check ./target/release/stel-diff "$C/synth" > /dev/null
python3 -I diff/synth/reduce.py "$C/reduce" > /dev/null
./target/release/stel-diff check "$C/reduce/spv" > /dev/null
sh diff/llama/gen.sh
sets="$C/synth/spv $C/reduce/spv $C/llama/run"
mkdir -p $O
for s in $sets; do ./target/release/stel-diff compile "$s"; done > $O/compile.txt
sh diff/waves.sh ./target/release/stel-diff $sets | tail -1
for r in radv radv2; do
  scripts/cool.sh
  rm -rf $O/$r
  $capped ./target/release/stel-diff run --loader $L --icd $RADV --out $O/$r $sets > /dev/null 2>&1
done
WATCHDOG_SECS=600 STEL_VFIO_LOG=$O/payload.log \
  scripts/vfio-run.sh ./target/release/stel-diff run --loader $L \
  --icd "$repo/hosts/vfio/stel_icd.json" --out $O/stel --skip-done --timeout-ms 2000 $sets
./target/release/stel-diff compare $O/radv $O/radv2 $sets | tail -1
./target/release/stel-diff compare $O/radv $O/stel $sets > $O/compare.txt
tail -1 $O/compare.txt
