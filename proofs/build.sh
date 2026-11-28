#!/bin/sh
# Builds the proofs. Lake's packages, mathlib's 7 GB of built files among
# them, are kept once per machine for each manifest and toolchain, and every
# checkout links to them; a build that writes there holds their lock.
set -eu
cd "$(dirname "$0")"
key=$(cat lean-toolchain lake-manifest.json | sha256sum | cut -c1-16)
packages=${XDG_CACHE_HOME:-$HOME/.cache}/stel/lake/$key
mkdir -p "$packages" .lake
if [ "$(readlink .lake/packages)" != "$packages" ]; then
  # Packages fetched here before they were shared become the machine's.
  if [ -d .lake/packages ] && [ ! -L .lake/packages ] && [ -z "$(ls -A "$packages")" ]; then
    rmdir "$packages"
    mv .lake/packages "$packages"
  fi
  rm -rf .lake/packages
  ln -s "$packages" .lake/packages
fi
exec flock "$packages.lock" sh -c 'lake exe cache get && lake build --wfail'
