#!/bin/sh
# Run a command in the dev shell, entering it unless already inside:
#   scripts/shell.sh COMMAND...
#
# The shell is kept as a profile under target/, which holds it and all it
# names against the store's collector: what was fetched once stays fetched.
[ -z "${STEL_SHELL:-}" ] || exec "$@"
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$root/target"
exec nix develop "$root" --profile "$root/target/shell" -c "$@"
