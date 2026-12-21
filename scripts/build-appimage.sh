#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
[[ $(uname -sm) == "Linux x86_64" ]] || { echo "Requires Linux x86_64" >&2; exit 1; }
case ${1:-} in
    ""|--payload-only) ;;
    *) echo "Usage: $0 [--payload-only]" >&2; exit 2 ;;
esac

# Keep the API token out of Cargo, the downloaded runtime and the IDE.
api_token=${APPIMAGE_API_TOKEN:-}
unset APPIMAGE_API_TOKEN
source scripts/linux-package.sh
out="$target/appimage"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
testdir=$(mktemp -d "/tmp/Chawpick test.XXXXXXXX")
trap 'rm -rf "$work" "$testdir"' EXIT
app="$work/AppDir"
base="$id-$version-linux-x86_64"
expected="$name $version (appimage)"

# Fail before compiling if the runtime is unavailable.
if [[ ${1:-} != --payload-only ]]; then
    digest=$(APPIMAGE_API_TOKEN="$api_token" python3 scripts/appimage_runtime.py "$work/runtime")
    readelf -l "$work/runtime" > "$work/headers"
    if grep -q INTERP "$work/headers"; then echo "Expected a static runtime" >&2; exit 1; fi
fi
unset api_token

CHAWPICK_PACKAGE=appimage cargo build --locked --release -p "$id"
desktop_id="$id-appimage"
stage_linux_app "$app" "$desktop_id" "$name (AppImage)"
ln -s "usr/bin/$id" "$app/AppRun"
ln -s "usr/share/icons/hicolor/256x256/apps/$desktop_id.png" "$app/$desktop_id.png"
ln -s "$desktop_id.png" "$app/.DirIcon"
ln -s "usr/share/applications/$desktop_id.desktop" "$app/$desktop_id.desktop"
ldd "$app/AppRun" | tee "$work/libs"
if grep -q 'not found' "$work/libs"; then exit 1; fi

mksquashfs "$app" "$work/payload" -noappend -all-root -comp gzip -no-progress
(
    cd "$testdir"
    unsquashfs -no-progress -d extracted "$work/payload"
    test -s extracted/.DirIcon
    test -s "extracted/$desktop_id.desktop"
    test "$(extracted/AppRun --version)" = "$expected"
)
if [[ ${1:-} == --payload-only ]]; then
    mv "$work/payload" "$out/$base.squashfs"
    echo "Verified payload only: $out/$base.squashfs"
    exit 0
fi

image="$work/$base.AppImage"
cat "$work/runtime" "$work/payload" > "$image"
chmod 755 "$image"
(
    cd "$testdir"
    cp "$image" .
    test -x "./$base.AppImage"
    test "$(APPIMAGE_EXTRACT_AND_RUN=1 "./$base.AppImage" --version)" = "$expected"
)
mv "$image" "$out/"
echo "Verified $out/$base.AppImage ($digest)"
