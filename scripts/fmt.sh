#!/bin/sh
# Format every file the gate's fmt step checks, with the dev shell's tools:
# a rustfmt from outside it orders imports otherwise, and the step fails.
[ -n "${STEL_SHELL:-}" ] || exec "$(dirname "$0")/shell.sh" "$0" "$@"
cd "$(dirname "$0")/.." || exit 2
cargo fmt --all &&
  ruff format --quiet . &&
  shfmt -i 2 -sr -w $(git ls-files | xargs shfmt -f) &&
  alejandra --quiet $(git ls-files "*.nix") &&
  clang-format -i $(git ls-files "*.c" "*.h" "*.cpp")
