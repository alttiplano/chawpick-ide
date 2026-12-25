# Shared code

Start with the module that owns the behavior. Move code here when two independent
callers need the same behavior and can use it through a small, stable API.

| What are you changing? | Where does it belong? |
| --- | --- |
| Compile-time access to bundled artwork and audio | `assets/` (`app-assets`) |
| Shared colors, typography and dimensions | `design/src/theme/` |
| Reusable controls, including the button used by audio and window controls | `design/src/components/` |
| Motion preferences and easing functions | `design/src/motion/` |
| Window controls, dragging and resizing | `window/src/frame.rs` |
| Saving and restoring window size and maximization | `window/src/state.rs` |
| System theme and reduced motion | `window/src/portal.rs` and `window/src/reduced_motion.rs` |
| A screen's layout, copy or animation timing | The screen's own module |
| Terminal sessions or chat history | The feature that owns the data |

## Bundled assets

Use `app-assets` for files embedded from the workspace's `assets/` directory. Paths use
forward slashes. Each invocation embeds only the requested file at compile time.

| Example | Base directory | Result |
| --- | --- | --- |
| `app_assets::icon!("chawpick.svg")` | `assets/icons/` | SVG text |
| `app_assets::app_icon!("app-icon.png")` | `assets/app-icon/` | Bytes |
| `app_assets::image_asset!("get-started/models.png")` | `assets/images/` | Bytes |
| `app_assets::audio!("previews/es/coral.ogg")` | `assets/audio/` | Bytes |
| `app_assets::font!("interface/ReefSans.ttf")` | `assets/fonts/` | Bytes |
| `app_assets::font!("code/FiraWave.ttf")` | `assets/fonts/` | Bytes |

Inside the title bar, `title_icon!("i-title-bar-left/settings.svg")` adds the
`layout/icons-title-bar/` prefix to the icon path. Keep such shortcuts local to their view.
Tests that inventory directories should read the original files independently.

Group layout icons by the component that displays them under `assets/icons/layout/`.
Use kebab-case for folders and SVG files. The title bar's panel toggles belong in
`icons-title-bar/i-title-bar-right/` with paired `-visible.svg` and `-hidden.svg` variants.
Reserve `icons-status-bar/` for status bar icons and `icons-panels/i-panel-{left,bottom,right}/`
for icons displayed inside each panel.

## Dependency rules

- UI and feature views may depend on `app-design`. Keep shared crates independent
  of `app-ui` and individual features. Keep rendering out of feature engines.
- Pass state in and return interactions. The caller decides what a click does.
  A shared button can draw a focus ring. Only the window handles a close request.
- Use `app-window` for native window behavior. The host chooses when to switch
  layouts and which actions to draw in the title bar. Keep screen transitions,
  account state and update panels in the host.
- Keep services such as accounts, preferences and updates in their existing crates.
  Coordinate features through their public APIs in the application.

Before changing a shared API, check every caller and test the affected views.
Add a shared crate only for a concrete responsibility with working callers and tests.
Register it in the root `Cargo.toml` and inherit workspace dependencies and lints.
