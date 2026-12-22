#!/usr/bin/env bash
set -euo pipefail
umask 022

cd "$(dirname "$0")/../.."
source scripts/linux/package.sh
[[ $(dpkg --print-architecture) == "$deb_arch" ]] || {
    echo "Expected Debian architecture $deb_arch" >&2
    exit 1
}
out="$target/deb"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
file="$base.deb"

CHAWPICK_PACKAGE=deb cargo build --locked --release -p "$id"
cargo build --locked --release -p app-update --features deb-helper --bin chawpick-deb
check_linux_elf "$target/release/chawpick-deb"
install -Dm755 "$target/release/chawpick-deb" "$work/root/usr/lib/$id/chawpick-deb"
stage_linux_app "$work/root"
chmod -R go-w "$work/root"
desktop="usr/share/applications/$id.desktop"
sed -i "s|^Exec=$id |Exec=/usr/bin/$id |" "$work/root/$desktop"
desktop-file-validate "$work/root/$desktop"
install -Dm644 LICENSE-GPL "$work/root/usr/share/doc/$id/LICENSE-GPL"
install -Dm644 LICENSE "$work/root/usr/share/doc/$id/LICENSE-MIT"

export APP_ARCH="$deb_arch" APP_ID="$id" APP_NAME="$name" APP_VERSION="$version"
package=$(jq -ce --arg id "$id" '.packages[] | select(.name == $id)' <<< "$metadata")
APP_REPOSITORY=$(jq -er .repository <<< "$package")
APP_LICENSE=$(jq -er .license <<< "$package")
export APP_REPOSITORY APP_LICENSE
config="$PWD/packaging/linux/nfpm.yaml"
cd "$work"
# dpkg-shlibdeps reads the minimum versions from the linked symbols.
mkdir debian
printf 'Source: %s\n\nPackage: %s\nArchitecture: %s\n' "$id" "$id" "$deb_arch" > debian/control
deps=$(dpkg-shlibdeps -O "root/usr/bin/$id" "root/usr/lib/$id/chawpick-deb")
SHLIBS=${deps#shlibs:Depends=}
export SHLIBS
[[ "$SHLIBS" == *libc6* ]]
envsubst < "$config" > nfpm.yaml
nfpm pkg --config nfpm.yaml --packager deb --target "$file"

dpkg-deb --info "$file"
check_linux_value "DEB Package" "$id" dpkg-deb -f "$file" Package
check_linux_value "DEB Architecture" "$deb_arch" dpkg-deb -f "$file" Architecture
check_linux_value "DEB Version" "$version" dpkg-deb -f "$file" Version
depends=$(dpkg-deb -f "$file" Depends)
[[ "$depends" == *libxkbcommon-x11-0* && "$depends" == *libc6* ]]
dpkg-deb -x "$file" extracted
diff -qr root extracted
for exe in "extracted/usr/bin/$id" "extracted/usr/lib/$id/chawpick-deb"; do
    check_linux_value "$exe permissions" 755 stat -c %a "$exe"
done
check_linux_value "DEB --version" "$name $version (deb)" "extracted/usr/bin/$id" --version
mv "$file" "$out/"
echo "Verified $out/$file"
