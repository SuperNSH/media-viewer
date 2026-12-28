#!/usr/bin/env bash
set -euo pipefail
binary=$1
shift
remote=/data/local/tmp/$(basename "$binary")
adb push "$binary" "$remote" > /dev/null
adb shell chmod 755 "$remote"
adb shell "cd /data/local/tmp && TMPDIR=/data/local/tmp $remote $*"
