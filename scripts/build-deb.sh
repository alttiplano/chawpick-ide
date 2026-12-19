#!/usr/bin/env bash
set -euo pipefail
umask 022

cd "$(dirname "$0")/.."
[[ $(uname -sm) == "Linux x86_64" && $(dpkg --print-architecture) == amd64 ]] || {
    echo "Requires Linux x86_64 with Debian amd64 tools" >&2
    exit 1
}
source scripts/linux-package.sh
out="$target/deb"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
file="$id-$version-linux-x86_64.deb"

CHAWPICK_PACKAGE=deb cargo build --locked --release -p "$id"
cargo build --locked --release -p app-update --features deb-helper --bin chawpick-deb
install -Dm755 "$target/release/chawpick-deb" "$work/root/usr/lib/$id/chawpick-deb"
stage_linux_app "$work/root"
chmod -R go-w "$work/root"
desktop="usr/share/applications/$id.desktop"
sed -i "s|^Exec=$id |Exec=/usr/bin/$id |" "$work/root/$desktop"
desktop-file-validate "$work/root/$desktop"
install -Dm644 LICENSE-GPL "$work/root/usr/share/doc/$id/LICENSE-GPL"
install -Dm644 LICENSE "$work/root/usr/share/doc/$id/LICENSE-MIT"

export APP_ID="$id" APP_NAME="$name" APP_VERSION="$version"
package=$(jq -ce --arg id "$id" '.packages[] | select(.name == $id)' <<< "$metadata")
APP_REPOSITORY=$(jq -er .repository <<< "$package")
APP_LICENSE=$(jq -er .license <<< "$package")
export APP_REPOSITORY APP_LICENSE
config="$PWD/packaging/linux/nfpm.yaml"
cd "$work"
# dpkg-shlibdeps reads the minimum versions from the linked symbols.
mkdir debian
printf 'Source: %s\n\nPackage: %s\nArchitecture: amd64\n' "$id" "$id" > debian/control
deps=$(dpkg-shlibdeps -O "root/usr/bin/$id" "root/usr/lib/$id/chawpick-deb")
SHLIBS=${deps#shlibs:Depends=}
export SHLIBS
[[ "$SHLIBS" == *libc6* ]]
envsubst < "$config" > nfpm.yaml
nfpm pkg --config nfpm.yaml --packager deb --target "$file"

dpkg-deb --info "$file"
test "$(dpkg-deb -f "$file" Package)" = "$id"
test "$(dpkg-deb -f "$file" Architecture)" = amd64
test "$(dpkg-deb -f "$file" Version)" = "$version"
depends=$(dpkg-deb -f "$file" Depends)
[[ "$depends" == *libxkbcommon-x11-0* && "$depends" == *libc6* ]]
dpkg-deb -x "$file" extracted
diff -qr root extracted
test "$("extracted/usr/bin/$id" --version)" = "$name $version (deb)"
mv "$file" "$out/"
echo "Verified $out/$file"
