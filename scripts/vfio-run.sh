#!/usr/bin/env bash
# Runs a command with the card lent to vfio-pci, without root.
#
#   scripts/vfio-run.sh --noop
#   scripts/vfio-run.sh ./target/release/stel-vfio
#
# The system's stel-vfio-lend.service (scripts/vfio-lend.nix, a NixOS module)
# does the lending: as root it runs a pinned scripts/vfio-lend.sh to bind
# vfio-pci and hand this user the card's vfio group, as this user it runs the
# payload written here (the command, in this directory and environment, under
# a watchdog of WATCHDOG_SECS), and as root it gives the card back however
# that ended. The unit, not this shell, holds the payload, so a hangup here
# stops neither it nor the restoring.
#
# The card is lent only after a rest (scripts/cool.sh).
#
# The command's output goes to STEL_VFIO_LOG (by default a new file under
# /tmp), what vfio-lend.sh says to the unit's journal, and the command's status is
# this script's.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 [--noop | <command> [args...]]" >&2
  exit 2
fi
[[ $1 == --noop ]] && set -- sleep 1

log="${STEL_VFIO_LOG:-/tmp/stel-vfio-run-$(date +%Y%m%d-%H%M%S)-$$.log}"
dir="$XDG_RUNTIME_DIR/stel-vfio-lend"
mkdir -p "$dir"
# One payload at a time: the unit reads the file a second caller would rewrite.
exec 9> "$dir/lock"
flock -n 9 || {
  echo "the card is already lent" >&2
  exit 1
}
rm -f "$dir/rc"
{
  # This bash by its path: the unit's PATH, which finds the interpreter, has none.
  echo "#!$BASH"
  export -p
  printf 'cd %q\n' "$PWD"
  printf '%q ' timeout --signal=TERM --kill-after=5 "${WATCHDOG_SECS:-60}" "$@"
  printf '>> %q 2>&1\n' "$log"
  printf 'rc=$?\necho $rc > %q\nexit $rc\n' "$dir/rc"
} > "$dir/payload"
chmod +x "$dir/payload"

"$(dirname "$0")/cool.sh"
echo "[vfio-run] lending the card (log: ${log})" >&2
systemctl start stel-vfio-lend.service 2> /dev/null || true
if [[ ! -e "$dir/rc" ]]; then
  # The payload never finished: the lending refused, or the unit's own limit cut it off.
  journalctl --no-pager --invocation=0 --unit=stel-vfio-lend.service >&2
  exit 1
fi
exit "$(cat "$dir/rc")"
