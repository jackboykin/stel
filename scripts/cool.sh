#!/usr/bin/env bash
# Waits until the card at PCI_ADDR (by default 0000:03:00.0) is cool:
#
#   scripts/cool.sh
#
# Timings of one driver against the other should each start from the same
# card, so what runs one after another rests here between the two, and
# before the card is lent.
#
# No reading says the cooler has shed its heat: the junction and the fan
# are at rest ten seconds after a run. So the rest is COOL_REST_SECS (60),
# then until the memory, the slowest reading, is under COOL_MEMORY_C (62)
# by the driver's hwmon, if it has one. It gives up COOL_MOST_SECS (360) in
# with a status of 1.
set -euo pipefail

addr="${PCI_ADDR:-0000:03:00.0}"
memory="${COOL_MEMORY_C:-62}"

sleep "${COOL_REST_SECS:-60}"
hwmon=("/sys/bus/pci/devices/${addr}/hwmon"/hwmon*)
[[ -r "${hwmon[0]}/temp3_input" ]] || exit 0

until=$((SECONDS + ${COOL_MOST_SECS:-360}))
while :; do
  m=$(($(< "${hwmon[0]}/temp3_input") / 1000))
  if ((m < memory)); then
    echo "[cool] memory ${m} C" >&2
    exit 0
  fi
  if ((SECONDS >= until)); then
    echo "[cool] still warm: memory ${m} C" >&2
    exit 1
  fi
  sleep 5
done
