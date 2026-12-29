# Shared by the Linux package builds, from the workspace root.
case $(uname -sm) in
    "Linux x86_64") arch=x86_64; deb_arch=amd64 ;;
    "Linux aarch64") arch=aarch64; deb_arch=arm64 ;;
    *) echo "Requires native Linux x86_64 or aarch64" >&2; exit 1 ;;
esac
triple="$arch-unknown-linux-gnu"
[[ $(rustc -vV | sed -n 's/^host: //p') == "$triple" && -z ${CARGO_BUILD_TARGET:-} ]] || {
    echo "Expected native Rust host $triple without CARGO_BUILD_TARGET" >&2
    exit 1
}

check_linux_value() {
    local label=$1 expected_value=$2 actual
    shift 2
    actual=$("$@") || { echo "$label: command failed: $*" >&2; return 1; }
    if [[ "$actual" != "$expected_value" ]]; then
        printf '%s: expected "%s", got "%s"\n' "$label" "$expected_value" "$actual" >&2
        return 1
    fi
    echo "Verified $label: $actual"
}

check_linux_elf() {
    python3 -B scripts/check_native.py elf "$triple" "$1"
}

brand() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" crates/brand/src/lib.rs; }
id=$(brand MACHINE_NAME)
name=$(brand DISPLAY_NAME)
metadata=$(cargo metadata --locked --no-deps --format-version 1)
version=$(jq -er --arg id "$id" '.packages[] | select(.name == $id) | .version' <<< "$metadata")
target=$(jq -er .target_directory <<< "$metadata")

base="$id-$version-linux-$arch"

stage_linux_app() {
    local app=$1 desktop_id=${2:-$id} display_name=${3:-$name} icon relative
    check_linux_elf "$target/release/$id"
    install -Dm755 "$target/release/$id" "$app/usr/bin/$id"
    install -Dm644 assets/icons/explorer-icons/LICENSE "$app/usr/share/doc/$id/LICENSE-Lynx-Theme-Pro"
    mkdir -p "$app/usr/share/applications" "$app/usr/share/icons"
    for icon in assets/app-icon/hicolor/*/apps/"$id".*; do
        relative=${icon#assets/app-icon/}
        install -Dm644 "$icon" "$app/usr/share/icons/${relative%/*}/$desktop_id.${icon##*.}"
    done
    sed -e '/^#/d' -e "s/^Exec=@APP_ID@/Exec=$id/" -e "s/@APP_ID@/$desktop_id/g" -e "s/@DISPLAY_NAME@/$display_name/g" \
        packaging/linux/app.desktop.in > "$app/usr/share/applications/$desktop_id.desktop"
    desktop-file-validate "$app/usr/share/applications/$desktop_id.desktop"
}
