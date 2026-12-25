#!/usr/bin/env bash
# Run on the oldest supported Ubuntu release without requiring a FUSE mount.
set -euo pipefail
if [[ $# != 1 || ! -f $1 ]]; then
  echo "Expected one CORE AppImage" >&2
  exit 1
fi
image=$(realpath "$1")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
chmod +x "$image"
getconf GNU_LIBC_VERSION
"$image" --appimage-extract >/dev/null
xvfb-run -a dbus-run-session -- bash -eu <<'CHECK'
./squashfs-root/AppRun >app.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; cat app.log' EXIT
for i in {1..45}; do
  kill -0 "$pid"
  if xdotool search --onlyvisible --name CORE-FFX >/dev/null; then
    sleep 5
    kill -0 "$pid"
    xdotool search --onlyvisible --name CORE-FFX getwindowname
    echo 'CORE AppImage window opened and remained visible'
    exit 0
  fi
  sleep 1
done
echo "No CORE-FFX window appeared" >&2
exit 1
CHECK
