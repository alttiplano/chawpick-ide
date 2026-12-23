# Shared code

Start with the module that owns the behavior. Move code here when two independent
callers need the same behavior and can use it through a small, stable API.

| What are you changing? | Where does it belong? |
| --- | --- |
| Shared colors, typography and dimensions | `design/src/theme/` |
| Reusable controls, including the button used by audio and window controls | `design/src/components/` |
| Motion preferences and easing functions | `design/src/motion/` |
| Window controls, dragging and resizing | `window/src/frame.rs` |
| Saving and restoring window size and maximization | `window/src/state.rs` |
| System theme and reduced motion | `window/src/portal.rs` and `window/src/reduced_motion.rs` |
| A screen's layout, copy or animation timing | The screen's own module |
| Terminal sessions or chat history | The feature that owns the data |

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
