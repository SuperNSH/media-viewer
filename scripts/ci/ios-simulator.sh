#!/usr/bin/env bash
set -euo pipefail
device=$(xcrun simctl list devices available -j | jq -er '[.devices | to_entries[] | select(.key | test("SimRuntime.iOS")) | .value[] | select(.name | startswith("iPhone"))] | last.udid')
xcrun simctl boot "$device"
xcrun simctl bootstatus "$device" -b > /dev/null
echo "$device"
