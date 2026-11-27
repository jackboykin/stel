#!/bin/sh
# Writes the core's proved functions as Lean, through charon and aeneas at one
# pinned revision:
#
#   proofs/extract.sh           writes proofs/Stel/Core/{Types,Funs}.lean
#   proofs/extract.sh --check   fails unless those files are what it would write
#
# What is proved is what is named here: each function below, and whatever it calls.
set -eu
cd "$(dirname "$0")/.."
aeneas=github:AeneasVerif/aeneas/b434e6e83413c88a359dd15a2068885ccc4744c2
bitmap=crate::core_root::mem::BlockAllocator
from=
for f in new init reserve_range alloc_block alloc_contiguous free_block is_used free_blocks free_bytes; do
  from="$from --start-from $bitmap::$f"
done

O=$PWD/target/proofs
rm -rf "$O/Stel"
mkdir -p "$O"
# Both are built from source, which takes minutes: the links keep them from
# the store's collector, so that is paid once.
nix build "$aeneas#charon" --out-link "$O/charon"
nix build "$aeneas#aeneas" --out-link "$O/aeneas"
(cd core && CARGO_TARGET_DIR=$O/cargo "$O/charon/bin/charon" cargo --preset=aeneas $from --dest-file "$O/stel_core.llbc")
"$O/aeneas/bin/aeneas" -backend lean "$O/stel_core.llbc" \
  -split-files -dest "$O" -subdir Stel/Core -no-progress-bar
# The functions aeneas could not read are defined by hand in Stel/Core/FunsExternal.lean,
# and the build fails if one is missing there.
rm "$O/Stel/Core/FunsExternal_Template.lean"
for f in Types Funs; do
  if [ "${1:-}" = --check ]; then
    cmp "$O/Stel/Core/$f.lean" "proofs/Stel/Core/$f.lean"
  else
    cp "$O/Stel/Core/$f.lean" "proofs/Stel/Core/$f.lean"
  fi
done
