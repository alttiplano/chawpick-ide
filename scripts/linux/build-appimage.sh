#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
case ${1:-} in
    ""|--payload-only) ;;
    *) echo "Usage: $0 [--payload-only]" >&2; exit 2 ;;
esac

# Keep the API token out of Cargo, the downloaded runtime and the IDE.
api_token=${APPIMAGE_API_TOKEN:-}
unset APPIMAGE_API_TOKEN
source scripts/linux/package.sh
out="$target/appimage"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
testdir=$(mktemp -d "/tmp/Chawpick test.XXXXXXXX")
trap 'rm -rf "$work" "$testdir"' EXIT
app="$work/AppDir"
expected="$name $version (appimage)"

# Fail before compiling if the runtime is unavailable.
if [[ ${1:-} != --payload-only ]]; then
    digest=$(APPIMAGE_API_TOKEN="$api_token" python3 -B -m scripts.linux.appimage_runtime "$work/runtime" "$arch")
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
    check_linux_value "AppRun permissions" 755 stat -Lc %a extracted/AppRun
    test -s extracted/.DirIcon
    test -s "extracted/$desktop_id.desktop"
    check_linux_value "AppRun --version" "$expected" extracted/AppRun --version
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
    check_linux_value "AppImage --version" "$expected" env APPIMAGE_EXTRACT_AND_RUN=1 "./$base.AppImage" --version
)
mv "$image" "$out/"
echo "Verified $out/$base.AppImage ($digest)"
