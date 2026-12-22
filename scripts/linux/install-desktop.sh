#!/usr/bin/env bash
# Registers the app with the desktop for your user only (no sudo), so the dock and the
# Activities view show the name and icon from the project while you develop with `cargo run`.
#
#   scripts/linux/install-desktop.sh            install, or refresh after changing the name or icon
#   scripts/linux/install-desktop.sh --remove   undo
#
# The .deb does the same system-wide; this is only for development.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
brand() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" "$root/crates/brand/src/lib.rs"; }
id="$(brand MACHINE_NAME)"
name="$(brand DISPLAY_NAME)"
dev_id="$id-dev"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"

entry="$apps/$dev_id.desktop"
marker="X-Chawpick-Managed=development"
if [[ -L $entry ]] || { [[ -e $entry ]] && ! grep -Fxq "$marker" "$entry"; }; then
    echo "Keeping custom launcher: $entry" >&2
    exit 1
fi

refresh() {
    # GNOME rescans an icon folder only when the folder's timestamp changes; overwriting a file
    # doesn't change it, so touch the theme folder to make the dock pick up the new icon.
    touch "$icons"
    # Only refresh an icon cache that already exists; without one, GTK reads the folders directly.
    if [ -f "$icons/icon-theme.cache" ]; then gtk-update-icon-cache -q -t -f "$icons" || true; fi
    update-desktop-database -q "$apps" 2>/dev/null || true
}

if [ "${1:-}" = "--remove" ]; then
    rm -f "$entry"
    for icon in "$icons"/*/apps/"$dev_id".{png,svg}; do
        [[ ! -L $icon ]] && rm -f "$icon"
    done
    refresh
    echo "Removed $dev_id from the desktop."
    exit 0
fi

# Desktop entry: fill in the name and id, and point Exec at the dev build instead of /usr/bin.
esc() { printf '%s' "$1" | sed 's/[&|\\]/\\&/g'; }
# The Exec path is quoted, so a project folder with spaces works. Inside the quotes the Desktop
# Entry spec wants \ " ` $ after a backslash, written twice because the file format unescapes
# once first, and % written as %%.
exec_path() {
    printf '"%s"' "$(printf '%s' "$1" | sed -e 's/\\/\\\\\\\\/g' -e 's/["`$]/\\\\&/g' -e 's/%/%%/g')"
}
render_entry() {
    sed -e '/^#/d' \
        -e "s|^Exec=@APP_ID@|Exec=$(esc "$(exec_path "$root/target/debug/$id")")|" \
        -e "s|@APP_ID@|$(esc "$1")|g" \
        -e "s|@DISPLAY_NAME@|$(esc "$2")|g" \
        "$root/packaging/linux/app.desktop.in"
}

# Use the checked-in icons. Regenerate them with app-icon.sh after artwork changes.
mkdir -p "$apps"
for icon in "$root"/assets/app-icon/hicolor/*/apps/"$id".*; do
    size=$(basename "$(dirname "$(dirname "$icon")")")
    install -Dm644 "$icon" "$icons/$size/apps/$dev_id.${icon##*.}"
done
tmp=$(mktemp "$apps/.$dev_id.XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
render_entry "$dev_id" "$name (Dev)" > "$tmp"
echo "$marker" >> "$tmp"
chmod 644 "$tmp"
mv -T "$tmp" "$entry"

# Retire only the exact launcher previously generated for this checkout.
legacy="$apps/$id.desktop"
if [[ -f $legacy && ! -L $legacy ]] && cmp -s "$legacy" <(render_entry "$id" "$name"); then
    mv -nT "$legacy" "$legacy.dev-backup"
fi
refresh
echo "Installed $dev_id for $USER. Restart the app to see it."
