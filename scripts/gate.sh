#!/bin/sh
# One door to every check, in three tiers:
#
#   scripts/gate.sh             fast: what every change gets, in seconds
#   scripts/gate.sh push        fast and push, all offline: what master needs
#   scripts/gate.sh gold        the card and the long runs
#   scripts/gate.sh step...     only these steps; `mutants` takes a file to keep to,
#                               `seeds`, `faults` and `seams` how many seeds to run,
#                               `card` how many cases to count for each it runs
#   scripts/gate.sh --list      each step, its tier, its last time, its command
#   scripts/gate.sh --passed [revision]
#                               the steps recorded as passed on that revision's
#                               tree, or on the working tree as it stands, and
#                               whether that is all of fast and push
#
# Steps run side by side, logging to target/gate/, each in a memory group of
# its own (scripts/held.sh), and what it held is said beside its time. A pass is recorded as a
# git note on the tree (refs/notes/gate), and a tier skips that step on that
# tree again; a step named alone always runs.
set -u
cd "$(dirname "$0")/.." || exit 2
O=target/gate
mkdir -p $O

# The toolchain ships no arm64 library, so cargo builds it from the pinned source,
# which stable cargo does only when told it is building the toolchain itself.
arm64="RUSTC_BOOTSTRAP=1 RUSTFLAGS=-Dwarnings __CARGO_TESTS_ONLY_SRC_ROOT=${RUST_LIB_SRC:-} cargo check -Zbuild-std"
shell='$(git ls-files | xargs shfmt -f)'
# Every C and nix file, listed when the step runs: a list written out here would break the table's lines.
c='$(git ls-files "*.c" "*.h" "*.cpp")'
nix='$(git ls-files "*.nix")'
# The extractors read apart and take seconds each, so they run side by side.
regs="python3 tools/extract-regs/extract.py --linux \$STEL_LINUX --check"
mesa="python3 tools/extract-mesa/extract.py --mesa \$STEL_MESA --check"
vk="python3 tools/extract-vk/extract.py --headers \$STEL_VULKAN_HEADERS --check"
spirv="python3 tools/extract-spirv/extract.py --headers \$STEL_SPIRV_HEADERS --check"
gl="python3 tools/extract-gl/extract.py --registry \$STEL_GL_REGISTRY --check"
egl="python3 tools/extract-egl/extract.py --registry \$STEL_EGL_REGISTRY --check"
isa="python3 tools/extract-isa/extract.py --isa \$STEL_AMD_ISA --check"
av1="python3 tools/extract-av1/extract.py --spec \$STEL_AV1_SPEC --check"
h264="python3 tools/extract-h264/extract.py --spec \$STEL_H264_SPEC --check"
discovery="cc -std=c11 -Wall -Werror -I \$STEL_LINUX/drivers/gpu/drm/amd/include -o $O/discovery core/testdata/navi48-discovery.c && $O/discovery > $O/discovery.bin && cmp $O/discovery.bin core/testdata/navi48-discovery.bin"
vbios="cc -std=c11 -Wall -Werror -I \$STEL_LINUX/drivers/gpu/drm/amd/include -o $O/vbios core/testdata/navi48-vbios.c && $O/vbios > $O/vbios.bin && cmp $O/vbios.bin core/testdata/navi48-vbios.bin"
conform="STEL_UNPROVEN=1 cargo run --quiet --package stel-conform --"
# The cts runs both wave sizes at once, each on half the cores: on all of
# them, each case would take twice as long and the slowest would time out.
# OpenGL ES comes after, one case in fifteen: of an even count, those that come
# in pairs would all be of one shader stage.
half=$(($(nproc) / 2))
cts="tools/cts/run --jobs $half & w=\$!; tools/cts/run --wave64 --jobs $half && wait \$w && tools/cts/run --gles --every 15"

steps() {
  cat << E
fmt|fast|{ cargo fmt --all --check && ruff format --check . && shfmt -i 2 -sr -d $shell && alejandra --quiet --check $nix && clang-format --dry-run --Werror $c; } || { echo "scripts/fmt.sh writes it"; false; }
lint|fast|cargo lint
clippy|fast|CARGO_TARGET_DIR=target/clippy cargo clippy --workspace --all-targets -- -D warnings
test|fast|scripts/tests.sh $O
arm64|push|$arm64=core,alloc --target aarch64-unknown-none -p stel-core -p stel-compiler -p stel-sim -p stel-codec && $arm64=std --target aarch64-unknown-linux-gnu -p stel-compiler -p stel-vk
object|push|nix build .#module.obj --out-link $O/module && cargo lint object $O/module-obj
extract|push|$regs & r=\$!; $mesa & m=\$!; $vk & v=\$!; $spirv & s=\$!; $gl & g=\$!; $egl & e=\$!; $isa & i=\$!; $av1 & a=\$!; $h264 & h=\$!; $discovery && $vbios; d=\$?; wait \$r && wait \$m && wait \$v && wait \$s && wait \$g && wait \$e && wait \$i && wait \$a && wait \$h && [ \$d = 0 ]
proofs|push|proofs/extract.sh --check && proofs/build.sh
cts|push|$cts
card|gold|tools/cts/run --card --every \${1:-1} && $conform --icd target/release/libstel_drm.so --draws --only vertex --jobs 1 --out $O/draws
conform|push|cargo build --quiet --profile suite --package stel-mock && $conform --icd target/suite/libstel_mock.so --out $O/conform
codec|push|cargo run --quiet --profile suite --package stel-codec-judge -- av1 \$STEL_AV1_VECTORS codec/judge/av1.txt && cargo run --quiet --profile suite --package stel-codec-judge -- h264 \$STEL_H264_VECTORS codec/judge/h264.txt --part
argon|gold|nix build .#av1-argon --out-link $O/argon && cargo run --quiet --profile suite --package stel-codec-judge -- argon $O/argon codec/judge/argon.txt
h264|gold|nix build .#h264-vectors --out-link $O/h264 && cargo run --quiet --profile suite --package stel-codec-judge -- h264 $O/h264 codec/judge/h264.txt
seeds|gold|STEL_SEEDS=\${1:-40000} cargo test --package stel-core every_seed
faults|gold|STEL_SEEDS=\${1:-8} STEL_FAULTS_EVERY=1 cargo test --package stel-core each_failure
seams|gold|STEL_SEEDS=\${1:-8192} cargo test --release --package stel-core each_kind_of_write
proofmutants|gold|python3 -I proofs/mutants.py $O/proofmutants \${1:-}
mutants|gold|{ cargo mutants --package stel-core --jobs 8 --output $O \${1:+--file \$1}; s=\$?; [ \$s = 0 ] || [ \$s = 2 ] || [ \$s = 3 ]; } && cargo lint mutants $O/mutants.out
E
}

tiers() {
  for t; do steps | grep "|$t|" | cut -d'|' -f1; done
}

# The working tree as a tree object: tracked and untracked files, ignored ones left out.
tree() {
  cp "$(git rev-parse --git-path index)" $O/index
  GIT_INDEX_FILE=$O/index git add --all . && GIT_INDEX_FILE=$O/index git write-tree
}

passed() {
  git notes --ref=gate show "$1" 2> /dev/null
}

# Asking for a pass needs only git, so it is answered outside the dev shell.
case ${1:-} in
--passed)
  if [ -n "${2:-}" ]; then on=$(git rev-parse --verify --quiet "$2^{tree}") || exit 2; else on=$(tree); fi
  have=$(passed "$on")
  [ -z "$have" ] || printf '%s\n' "$have"
  missing=
  for step in $(tiers fast push); do
    printf '%s\n' "$have" | grep -qx "$step" || missing="$missing $step"
  done
  [ -z "$missing" ] || echo "not passed:$missing" >&2
  [ -z "$missing" ]
  exit
  ;;
esac
[ -n "${STEL_SHELL:-}" ] || exec scripts/shell.sh scripts/gate.sh "$@"
case ${1:-} in
--list)
  steps | while IFS='|' read -r name tier command; do
    took=$(cat "$O/$name.took" 2> /dev/null || echo "not run here yet")
    took="$took $(cat "$O/$name.held" 2> /dev/null)"
    printf '%-12s %-5s %s\n             %s\n' "$name" "$tier" "$took" "$command"
  done
  exit
  ;;
esac

before=$(tree)
have=$(passed "$before")
[ $# -gt 0 ] || set -- fast
word() {
  case $1 in fast | push | gold) return 0 ;; esac
  steps | grep -q "^$1|"
}
budget=0
plan=
while [ $# -gt 0 ]; do
  case $1 in
  fast | push | gold)
    case $1 in
    fast) t=fast b=60 ;;
    push) t='fast push' b=300 pushed=1 ;;
    gold) t=gold b=0 ;;
    esac
    [ $b -le $budget ] || budget=$b
    shift
    for step in $(tiers $t); do
      if printf '%s\n' "$have" | grep -qx "$step"; then
        printf 'kept  %s\n' "$step"
      else
        plan="$plan $step"
      fi
    done
    continue
    ;;
  esac
  name=$1
  shift
  argument=
  if [ $# -gt 0 ] && ! word "$1"; then
    argument=$1
    shift
  fi
  plan="$plan $name${argument:+=$argument}"
done

began=$(date +%s)
for each in $plan; do
  name=${each%%=*} argument=${each#*=}
  [ "$argument" != "$each" ] || argument=
  command=$(steps | grep "^$name|" | cut -d'|' -f3-)
  tier=$(steps | grep "^$name|" | cut -d'|' -f2)
  rm -f "$O/$name.ok"
  if [ -z "$command" ]; then
    echo "FAIL  $name (no such step; --list names them)"
    continue
  fi
  (
    [ "$tier" = gold ] || export STEL_OFFLINE=1
    start=$(date +%s%N)
    nice scripts/held.sh "$O/$name.held" sh -c "$command" "$name" $argument > "$O/$name.log" 2>&1
    status=$?
    held=$(cat "$O/$name.held" 2> /dev/null)
    ms=$((($(date +%s%N) - start) / 1000000))
    took=$(printf '%d.%ds%s' $((ms / 1000)) $((ms % 1000 / 100)) "${argument:+ for $argument}")
    echo "$took" > "$O/$name.took"
    if [ $status = 0 ]; then
      : > "$O/$name.ok"
      printf 'ok    %-12s %-7s %s\n' "$name" "$took" "$held"
    else
      printf 'FAIL  %-12s %-7s %s (%s)\n' "$name" "$took" "$held" "$O/$name.log"
    fi
  ) &
done
wait
took=$(($(date +%s) - began))
if [ $budget -gt 0 ] && [ $took -gt $budget ]; then
  slowest=$(for each in $plan; do echo "$(cat "$O/${each%%=*}.took") ${each%%=*}"; done | sort -rn | head -n 1)
  echo "FAIL  budget       ${took}s, past ${budget}s; the slowest step: $slowest"
  over=1
fi
if [ -n "${pushed:-}" ]; then
  git notes --ref=gate list | while read -r note tree; do
    git cat-file blob "$note" | grep -qx card && echo "$tree"
  done > $O/carded
  last=$(git log --format='%h %T' | awk 'NR == FNR { t[$1]; next } $2 in t { print $1; exit }' $O/carded -)
  if [ -z "$last" ]; then
    echo "card  has passed on no commit of this branch"
  else
    echo "card  last passed on $last; $(git rev-list --count "$last"..HEAD -- vk compiler core hosts) commits of driver code since"
  fi
fi

bad=${over:-0} ok=
for each in $plan; do
  name=${each%%=*}
  [ -e "$O/$name.ok" ] && ok="$ok $name" || bad=1
done
# A pass is of one tree: if a file changed under the run, nothing is recorded.
if [ -n "$ok" ] && [ "$(tree)" = "$before" ]; then
  all=$({
    printf '%s\n' "$have"
    printf '%s\n' $ok
  } | grep . | sort -u)
  git notes --ref=gate add --force --message "$all" "$before" 2> /dev/null
fi
exit $bad
