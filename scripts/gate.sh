#!/bin/sh
# One door to every check, from any directory and any prompt:
#
#   scripts/gate.sh             the gate: every step master's tip must pass
#   scripts/gate.sh step...     only these steps; `mutants` takes a file to keep to,
#                               `seeds`, `faults` and `seams` how many seeds to run,
#                               `card` how many cases to count for each it runs
#   scripts/gate.sh --list      each step, how long it last took here, and the
#                               bare command behind it
#   scripts/gate.sh --passed [revision]
#                               the steps recorded as passed on that revision's
#                               tree, or on the working tree as it stands, and
#                               whether that is the whole gate
#
# A step prints one line with how long it took, and keeps its log under
# target/gate/. A test in the ordinary suite that runs past three seconds
# fails it: work that wide belongs to a step that is not the gate. A step that
# passes is recorded against the tree it passed on, as a git note on the tree
# object (refs/notes/gate), so a rebase that changes no file keeps its passes.
# Nothing but the card judges what is drawn, so on a machine that has one the
# gate runs one case in sixteen of the conformance suite on it (`card`), and
# `scripts/gate.sh card 1` runs them all. Elsewhere the step is not the gate's.
# The pinned linux, mesa, Vulkan-Headers and SPIRV-Headers trees and AMD ISA
# archive the extractors read are the dev shell's.
set -u
cd "$(dirname "$0")/.." || exit 2
O=target/gate
mkdir -p $O

# The toolchain ships no arm64 library, so cargo builds it from the pinned source,
# which stable cargo does only when told it is building the toolchain itself.
arm64="RUSTC_BOOTSTRAP=1 RUSTFLAGS=-Dwarnings __CARGO_TESTS_ONLY_SRC_ROOT=${RUST_LIB_SRC:-} cargo check -Zbuild-std"
# Every shell file: the ones shfmt knows by name or first line, and the guest's, which busybox runs.
shell='$(git ls-files | xargs shfmt -f) $(git ls-files scripts/guest)'
# Every C and nix file, listed when the step runs: a list written out here would break the table's lines.
c='$(git ls-files "*.c" "*.h" "*.cpp")'
nix='$(git ls-files "*.nix")'
# A test past `warn,fail` milliseconds is named, past `fail` fails.
timed="RUSTC_BOOTSTRAP=1 RUST_TEST_TIME_UNIT=1000,3000 RUST_TEST_TIME_INTEGRATION=1000,3000 RUST_TEST_TIME_DOCTEST=1000,3000"
# The extractors read apart and take seconds each, so they run side by side.
regs="python3 tools/extract-regs/extract.py --linux \$STEL_LINUX --check"
mesa="python3 tools/extract-mesa/extract.py --mesa \$STEL_MESA --check"
vk="python3 tools/extract-vk/extract.py --headers \$STEL_VULKAN_HEADERS --check"
spirv="python3 tools/extract-spirv/extract.py --headers \$STEL_SPIRV_HEADERS --check"
isa="python3 tools/extract-isa/extract.py --isa \$STEL_AMD_ISA --check"
av1="python3 tools/extract-av1/extract.py --spec \$STEL_AV1_SPEC --check"
h264="python3 tools/extract-h264/extract.py --spec \$STEL_H264_SPEC --check"
discovery="cc -std=c11 -Wall -Werror -I \$STEL_LINUX/drivers/gpu/drm/amd/include -o $O/discovery core/testdata/navi48-discovery.c && $O/discovery > $O/discovery.bin && cmp $O/discovery.bin core/testdata/navi48-discovery.bin"
vbios="cc -std=c11 -Wall -Werror -I \$STEL_LINUX/drivers/gpu/drm/amd/include -o $O/vbios core/testdata/navi48-vbios.c && $O/vbios > $O/vbios.bin && cmp $O/vbios.bin core/testdata/navi48-vbios.bin"
# The suite of our own runs over the model twice: with queues that run as
# they are rung, and with queues that run only as the cpu waits.
conform="STEL_UNPROVEN=1 cargo run --quiet --package stel-conform -- --icd target/suite/libstel_mock.so --no-draw --seeds 2000 --out $O"
# The conformance suite judges compute in waves of 32 lanes, then of 64.
cts="tools/cts/run && tools/cts/run --wave64"
card=$(grep -qs 0x7550 /sys/bus/pci/devices/*/device && echo gate)

# name | in the gate | command
steps() {
  cat << E
fmt|gate|cargo fmt --all --check && ruff format --check . && shfmt -i 2 -sr -d $shell && alejandra --quiet --check $nix && clang-format --dry-run --Werror $c
lint|gate|cargo lint
check|gate|cargo check --workspace --all-targets && $arm64=core,alloc --target aarch64-unknown-none -p stel-core -p stel-compiler -p stel-sim -p stel-codec && $arm64=std --target aarch64-unknown-linux-gnu -p stel-compiler -p stel-vk
clippy|gate|cargo clippy --workspace --all-targets -- -D warnings
test|gate|$timed cargo test --workspace -- -Zunstable-options --ensure-time
object|gate|nix build .#module.obj --out-link $O/module && cargo lint object $O/module-obj
extract|gate|$regs & r=\$!; $mesa & m=\$!; $vk & v=\$!; $spirv & s=\$!; $isa & i=\$!; $av1 & a=\$!; $h264 & h=\$!; $discovery && $vbios; d=\$?; wait \$r && wait \$m && wait \$v && wait \$s && wait \$i && wait \$a && wait \$h && [ \$d = 0 ]
proofs|gate|proofs/extract.sh --check && proofs/build.sh
cts|gate|$cts
card|$card|tools/cts/run --card --every \${1:-16}
conform|gate|cargo build --quiet --profile suite --package stel-mock && $conform/conform && STEL_LAZY_QUEUES=1 $conform/conform-lazy
codec|gate|cargo run --quiet --profile suite --package stel-codec-judge -- av1 \$STEL_AV1_VECTORS codec/judge/av1.txt && cargo run --quiet --profile suite --package stel-codec-judge -- h264 \$STEL_H264_VECTORS codec/judge/h264.txt --part
argon||nix build .#av1-argon --out-link $O/argon && cargo run --quiet --profile suite --package stel-codec-judge -- argon $O/argon codec/judge/argon.txt
h264||nix build .#h264-vectors --out-link $O/h264 && cargo run --quiet --profile suite --package stel-codec-judge -- h264 $O/h264 codec/judge/h264.txt
seeds||STEL_SEEDS=\${1:-40000} cargo test --package stel-core every_seed
faults||STEL_SEEDS=\${1:-8} STEL_FAULTS_EVERY=1 cargo test --package stel-core each_failure
seams||STEL_SEEDS=\${1:-32} cargo test --release --package stel-core each_kind_of_write -- --nocapture
proofmutants||python3 -I proofs/mutants.py $O/proofmutants \${1:-}
mutants||{ cargo mutants --package stel-core --jobs 8 --output $O \${1:+--file \$1}; s=\$?; [ \$s = 0 ] || [ \$s = 2 ] || [ \$s = 3 ]; } && cargo lint mutants $O/mutants.out
E
}

# The working tree as a tree object: tracked and untracked files, ignored ones left out.
tree() {
  cp "$(git rev-parse --git-path index)" $O/index
  GIT_INDEX_FILE=$O/index git add --all . && GIT_INDEX_FILE=$O/index git write-tree
}

# Asking for a pass needs only git, so it is answered outside the dev shell.
case ${1:-} in
--passed)
  if [ -n "${2:-}" ]; then on=$(git rev-parse --verify --quiet "$2^{tree}") || exit 2; else on=$(tree); fi
  have=$(git notes --ref=gate show "$on" 2> /dev/null)
  [ -z "$have" ] || printf '%s\n' "$have"
  missing=
  for step in $(steps | grep '|gate|' | cut -d'|' -f1); do
    printf '%s\n' "$have" | grep -qx "$step" || missing="$missing $step"
  done
  [ -z "$missing" ] || echo "not passed:$missing" >&2
  [ -z "$missing" ]
  exit
  ;;
esac
[ -n "${STEL_SHELL:-}" ] || exec nix develop . -c scripts/gate.sh "$@"
case ${1:-} in
--list)
  steps | while IFS='|' read -r name gate command; do
    took=$(cat "$O/$name.took" 2> /dev/null || echo "not run here yet")
    printf '%-8s %-20s %s\n         %s\n' "$name" "$took" "${gate:-not in the gate}" "$command"
  done
  exit
  ;;
esac

[ $# -gt 0 ] || set -- $(steps | grep '|gate|' | cut -d'|' -f1)
before=$(tree)
passed=
bad=0
while [ $# -gt 0 ]; do
  name=$1
  shift
  # A word that names no step is the argument of the step before it.
  argument=
  if [ $# -gt 0 ] && ! steps | grep -q "^$1|"; then
    argument=$1
    shift
  fi
  command=$(steps | grep "^$name|" | cut -d'|' -f3-)
  if [ -z "$command" ]; then
    echo "FAIL  $name (no such step; --list names them)"
    bad=1
  else
    start=$(date +%s%N)
    nice sh -c "$command" "$name" $argument > "$O/$name.log" 2>&1
    status=$?
    ms=$((($(date +%s%N) - start) / 1000000))
    took=$(printf '%d.%ds%s' $((ms / 1000)) $((ms % 1000 / 100)) "${argument:+ for $argument}")
    echo "$took" > "$O/$name.took"
    if [ $status = 0 ]; then
      printf 'ok    %-8s %s\n' "$name" "$took"
      passed="$passed $name"
    else
      printf 'FAIL  %-8s %s (%s)\n' "$name" "$took" "$O/$name.log"
      bad=1
    fi
  fi
done
# A pass is of one tree: if a file changed under the run, nothing is recorded.
if [ -n "$passed" ] && [ "$(tree)" = "$before" ]; then
  all=$({
    git notes --ref=gate show "$before" 2> /dev/null
    printf '%s\n' $passed
  } | sort -u)
  git notes --ref=gate add --force --message "$all" "$before" 2> /dev/null
fi
exit $bad
