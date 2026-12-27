#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
bin="$ANDROID_NDK_LATEST_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_x86_64_linux_android="$bin/x86_64-linux-android26-clang"
export AR_x86_64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$bin/x86_64-linux-android26-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUNNER="$PWD/scripts/ci/adb-run.sh"

status=0
cargo test -p nsh-media-viewer --target x86_64-linux-android --no-fail-fast || status=1

viewers=$(mktemp)
(
  while true; do
    top=$(adb shell dumpsys activity activities | grep -m1 -E 'topResumedActivity|mResumedActivity' || true)
    case "$top" in
      "" | *com.longbridge.nsh.host* | *auncher*) ;;
      *)
        echo "$top" >> "$viewers"
        sleep 3
        adb shell input keyevent KEYCODE_BACK
        ;;
    esac
    sleep 1
  done
) &
presser=$!
trap 'kill "$presser" 2> /dev/null || true' EXIT

(cd examples/smoke && nsh test --target android) || status=1
kill "$presser" 2> /dev/null || true

echo "activities that came to the front over the app:"
cat "$viewers"
grep -qi htmlviewer "$viewers" || { echo "no text viewer opened"; status=1; }
grep -qiE 'gallery|photos' "$viewers" || { echo "no picture viewer opened"; status=1; }
exit "$status"
