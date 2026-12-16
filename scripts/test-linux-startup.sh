#!/usr/bin/env bash
# Run inside the disposable packaging container on a private X display.
set -euo pipefail
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
./squashfs-root/AppRun &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in {1..60}; do
    kill -0 "$pid" || { wait "$pid"; exit 1; }
    if xdotool search --onlyvisible --name 'PulseAPK' >/dev/null; then
        echo "Verified PulseAPK window on $(getconf GNU_LIBC_VERSION)"
        exit 0
    fi
    sleep 0.5
done
echo "PulseAPK did not open a visible window" >&2
exit 1
