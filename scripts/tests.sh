#!/bin/sh
# Runs every test binary of the workspace at once, logging each to
# <dir>/test-<binary>.log and printing a failing one's tail.
#
#   scripts/tests.sh <dir>
set -eu
dir=$(realpath "$1")
export dir
cargo test --workspace --all-targets --no-run --quiet
cargo test --workspace --all-targets --no-run --message-format=json 2> /dev/null |
  jq -r 'select(.profile.test and .executable) | "\(.manifest_path | rtrimstr("/Cargo.toml")) \(.executable)"' |
  xargs -P 0 -L 1 sh -c 'cd "$0" && log=$dir/test-${1##*/}.log && "$1" -q > "$log" 2>&1 || { tail -n 40 "$log"; exit 1; }'
