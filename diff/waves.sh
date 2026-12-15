#!/bin/sh
# The simulator at 32 lanes against 64: every case of the sets run both
# ways and its buffers compared. A shader that asks its subgroup's size may
# answer differently; no other may, and none may run at one size only.
#   diff/waves.sh <stel-diff> <spv or dir>...
set -eu
bin=$1
shift
t=$(mktemp -d)
for w in 32 64; do "$bin" sim --wave $w --out "$t/$w" "$@" > /dev/null; done
same=0 differ=0 alone=0
for a in "$t"/32/*.bin "$t"/64/*.bin; do
  n=$(basename "$a")
  [ -e "$a" ] || continue
  if [ ! -e "$t/32/$n" ] || [ ! -e "$t/64/$n" ]; then
    alone=$((alone + 1))
    echo "alone ${a#"$t"/}"
  elif [ "$a" = "$t/32/$n" ]; then
    if cmp -s "$a" "$t/64/$n"; then same=$((same + 1)); else
      differ=$((differ + 1))
      echo "differ ${n%.bin}"
    fi
  fi
done
grep -h '^fault' "$t/32/status" "$t/64/status" || true
echo "$same the same at 32 and 64 lanes, $differ differ, $alone ran at one only"
rm -r "$t"
[ $((differ + alone)) = 0 ]
