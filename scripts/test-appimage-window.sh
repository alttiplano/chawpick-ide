#!/usr/bin/env bash
set -euo pipefail

image=$(realpath "$1")
test -x "$image"
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
cd "$home"
HOME="$home" XDG_STATE_HOME="$home/.local/state" XDG_CONFIG_HOME="$home/.config" \
    XDG_DATA_HOME="$home/.local/share" APPIMAGE_EXTRACT_AND_RUN=1 xvfb-run -a bash -eu -c '
        "$1" &
        app=$!
        trap "kill $app 2>/dev/null || true" EXIT
        timeout 45 xdotool search --sync --onlyvisible --name "Chawpick IDE"
        kill -0 "$app"
    ' bash "$image"
