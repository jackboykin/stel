#!/bin/sh
# Run a command in a memory group of its own, and write what it took:
#   scripts/held.sh FILE COMMAND...
#
# The group is the command and all it starts, so its memory is counted apart
# from everything else on the machine, and FILE gets the most it held. It
# may hold half the machine's memory and no swap: past that the kernel kills
# its largest process, FILE says how many, and nothing outside the group
# feels it. A command started under one is counted there and runs as it is,
# as does any command where there is no systemd to make the group.
set -eu
file=$1
shift
# Inside the group, as its first process.
if [ "${STEL_HELD:-}" = "$file" ]; then
  status=0
  "$@" || status=$?
  group=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
  killed=$(awk '/^oom_kill / { print $2 }' "$group/memory.events")
  [ "$killed" = 0 ] && killed='' || killed=", $killed killed at $(numfmt --to=iec < "$group/memory.max")"
  echo "$(numfmt --to=iec < "$group/memory.peak")$killed" > "$file"
  exit $status
fi
rm -f "$file"
[ -z "${STEL_HELD:-}" ] && command -v systemd-run > /dev/null || exec "$@"
half=$(awk '/^MemTotal:/ { print int($2 / 2) "K" }' /proc/meminfo)
STEL_HELD=$file exec systemd-run --user --scope --quiet --collect -p MemoryMax="$half" -p MemorySwapMax=0 \
  -p OOMPolicy=continue "$0" "$file" "$@"
