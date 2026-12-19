#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
[[ $(uname -sm) == "Linux x86_64" ]] || { echo "Requires Linux x86_64" >&2; exit 1; }
case ${1:-} in
    ""|--payload-only) ;;
    *) echo "Usage: $0 [--payload-only]" >&2; exit 2 ;;
esac

brand() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" crates/brand/src/lib.rs; }
id=$(brand MACHINE_NAME)
name=$(brand DISPLAY_NAME)
metadata=$(cargo metadata --locked --no-deps --format-version 1)
version=$(jq -er --arg id "$id" '.packages[] | select(.name == $id) | .version' <<< "$metadata")
target=$(jq -er .target_directory <<< "$metadata")
out="$target/appimage"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
testdir=$(mktemp -d "/tmp/Chawpick test.XXXXXXXX")
trap 'rm -rf "$work" "$testdir"' EXIT
app="$work/AppDir"
base="$id-$version-linux-x86_64"
expected="$name $version (appimage)"

CHAWPICK_PACKAGE=appimage cargo build --locked --release -p "$id"
install -Dm755 "$target/release/$id" "$app/usr/bin/$id"
ln -s "usr/bin/$id" "$app/AppRun"
mkdir -p "$app/usr/share/applications" "$app/usr/share/icons"
cp -r assets/app-icon/hicolor "$app/usr/share/icons/"
ln -s "usr/share/icons/hicolor/256x256/apps/$id.png" "$app/$id.png"
ln -s "$id.png" "$app/.DirIcon"
sed -e '/^#/d' -e "s/@APP_ID@/$id/g" -e "s/@DISPLAY_NAME@/$name/g" \
    packaging/linux/app.desktop.in > "$app/usr/share/applications/$id.desktop"
ln -s "usr/share/applications/$id.desktop" "$app/$id.desktop"
desktop-file-validate "$app/$id.desktop"
ldd "$app/AppRun" | tee "$work/libs"
if grep -q 'not found' "$work/libs"; then exit 1; fi

mksquashfs "$app" "$work/payload" -noappend -all-root -comp gzip -no-progress
(
    cd "$testdir"
    unsquashfs -no-progress -d extracted "$work/payload"
    test -s extracted/.DirIcon
    test -s "extracted/$id.desktop"
    test "$(extracted/AppRun --version)" = "$expected"
)
if [[ ${1:-} == --payload-only ]]; then
    mv "$work/payload" "$out/$base.squashfs"
    echo "Verified payload only: $out/$base.squashfs"
    exit 0
fi

# Match the downloaded runtime against the digest for the same GitHub release asset.
api=https://api.github.com/repos/AppImage/type2-runtime/releases/tags/continuous
curl -fsSL --retry 3 "$api" > "$work/release.json"
asset=$(jq -ce '.assets[] | select(.name == "runtime-x86_64")' "$work/release.json")
digest=$(jq -er '.digest | select(test("^sha256:[a-f0-9]{64}$"))' <<< "$asset")
curl -fsSL --retry 3 "$(jq -er .browser_download_url <<< "$asset")" -o "$work/runtime"
echo "${digest#sha256:}  $work/runtime" | sha256sum -c -
readelf -l "$work/runtime" > "$work/headers"
if grep -q INTERP "$work/headers"; then echo "Expected a static runtime" >&2; exit 1; fi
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
