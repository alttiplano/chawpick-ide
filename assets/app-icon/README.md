# App icon

Edit [app-icon.svg](app-icon.svg) for the desktop icon. Keep its `id="logo"` path
in sync with [mark.svg](../logos/chawpick/mark.svg) in 100 × 100 coordinates.
The status bar, onboarding animation and Get Started image generator use the latter.

## Regenerate the icons

1. From the workspace root, run `scripts/assets/app-icon.sh` to update `app-icon.png` and `hicolor/`.
2. If the logo path changed, run `python3 scripts/assets/model-logos.py` to refresh the Get Started image.
3. Rebuild and restart the app. On Linux, run `scripts/linux/install-desktop.sh` to refresh the development launcher.

## Why keep both 256 px PNGs?

The generator copies the 256 px PNG from `hicolor/` to `app-icon.png` so the
window and AppImage launcher can use a stable path even if the app ID changes.
Linux, macOS and Windows packaging use the sizes under `hicolor/`. The update
panel uses the 64 px PNG.

The original icon artwork is licensed under the MIT license.
