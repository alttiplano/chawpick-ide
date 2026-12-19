# Shared by the Linux package builds, from the workspace root.
brand() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" crates/brand/src/lib.rs; }
id=$(brand MACHINE_NAME)
name=$(brand DISPLAY_NAME)
metadata=$(cargo metadata --locked --no-deps --format-version 1)
version=$(jq -er --arg id "$id" '.packages[] | select(.name == $id) | .version' <<< "$metadata")
target=$(jq -er .target_directory <<< "$metadata")

stage_linux_app() {
    local app=$1
    install -Dm755 "$target/release/$id" "$app/usr/bin/$id"
    mkdir -p "$app/usr/share/applications" "$app/usr/share/icons"
    cp -r assets/app-icon/hicolor "$app/usr/share/icons/"
    sed -e '/^#/d' -e "s/@APP_ID@/$id/g" -e "s/@DISPLAY_NAME@/$name/g" \
        packaging/linux/app.desktop.in > "$app/usr/share/applications/$id.desktop"
    desktop-file-validate "$app/usr/share/applications/$id.desktop"
}
