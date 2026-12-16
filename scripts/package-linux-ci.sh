#!/usr/bin/env bash
# Keep the distributed ELF binaries independent of the Actions runner's glibc.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/packages
# Include the version stamped in the checkout, without host build caches or Git credentials.
git ls-files -z | tar -cf - --null -T - | docker run --rm -i --platform linux/amd64 \
    -v "$(command -v appimagetool):/usr/local/bin/appimagetool:ro" \
    -v "$PWD/target/packages:/out" -w /build rust:1-bookworm bash -eu -c '
    tar -xf -
    apt-get update
    apt-get install -y --no-install-recommends python3 pkg-config libxkbcommon-dev libwayland-dev libx11-dev libfuse2 file \
        desktop-file-utils xvfb xauth xdotool libx11-xcb1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 fonts-dejavu-core
    # Extract the tool explicitly because containers do not have a FUSE device.
    (cd /tmp && /usr/local/bin/appimagetool --appimage-extract >/dev/null)
    mkdir -p /tmp/bin
    ln -s /tmp/squashfs-root/AppRun /tmp/bin/appimagetool
    PATH="/tmp/bin:$PATH" python3 scripts/package-rust.py
    # Launch the actual packaged GUI on the baseline libc, without FUSE or a physical display.
    getconf GNU_LIBC_VERSION
    target/packages/*.AppImage --appimage-extract >/dev/null
    timeout 45s xvfb-run -a bash scripts/test-linux-startup.sh
    cp target/packages/*.AppImage target/packages/*.AppImage.sha256 /out/
'
