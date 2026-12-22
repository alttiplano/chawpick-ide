# App icon

`app-icon.svg` is the only file you edit. Everything else in this folder is generated from it.

## Change the icon

1. Change the colour under `TILE COLOUR` in `app-icon.svg`,
   or replace `app-icon.svg` with your own square SVG (512×512 works best).
2. Run `scripts/assets/app-icon.sh` to regenerate `hicolor/` and `app-icon.png`.
3. Run `scripts/linux/install-desktop.sh` to refresh the development launcher. Rebuild and restart the app.

## Files

| File | What it is | Used by |
|---|---|---|
| `app-icon.svg` | The master | You |
| `app-icon.png` | 256 px render | Window icon, embedded by `apps/*/src/main.rs` (X11, Windows) |
| `hicolor/<size>/apps/<app id>.png`, `hicolor/scalable/apps/<app id>.svg` | Linux icon theme | Dock, app menu, `.deb` |

The source icon name uses `MACHINE_NAME` from `crates/brand`. Linux keeps this name for DEB
and adds `-dev` or `-appimage` to each corresponding launcher and installed icon.

Original artwork, MIT like the rest of the project.
