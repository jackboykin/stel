#!/bin/sh
# Builds the proofs. Mathlib's built files are fetched, not built.
set -eu
cd "$(dirname "$0")"
lake exe cache get
exec lake build --wfail
