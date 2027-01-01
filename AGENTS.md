# Working on Chawpick IDE

This repository contains a native Rust desktop application using egui/eframe 0.38.1.
Read [ARCHITECTURE.md](ARCHITECTURE.md) for the module map and follow the architecture boundaries below.
Check the actual code and Cargo manifests before assuming a planned module exists.

## Work with the owner

- “Te leo”, “I read you”, requests for an opinion or review, and similar discussion prompts
  mean analysis only. Present findings and wait for an explicit go-ahead before editing; when
  ready to execute, end with one brief line inviting a “go” (e.g., “Si te cuadra, dime «go»
  y lo aplico, o dime qué ajustamos.”).
- Implement only the authorized scope. When using a local plan, read the relevant steps.
  A plan alone does not authorize work. Preserve accepted behavior, text, visuals, timing
  and unrelated working-tree changes.
- When the owner approves a full phase, complete its steps in order. Validate each step
  before continuing without asking for a new “go” between steps. Pause only when the owner
  must act or make a significant decision. For manual steps such as running SQL in Supabase,
  provide the exact code and wait for the result before proceeding with dependent work.
- At the end of each phase, briefly explain how things worked before, what changed and how
  it helps. Report the files touched, checks actually run and remaining risks. If another
  phase follows, end with “¿Go para continuar con la fase [número]?” using the next phase
  number. Wait for explicit approval before starting it.
- `NOTES.md` is the owner's personal notebook. Leave it out of routine project reviews.
  Its ideas and checkboxes never authorize work. Edit it only when the owner explicitly
  asks you to change that file. Keep technical checklists in the relevant plan.
- The owner writes commits. Leave changes unstaged. Never stage, commit, reset, rebase, tag or
  push. Never publish releases, open issues or PRs, or post comments on the owner's behalf.
  Follow [CONTRIBUTING.md](CONTRIBUTING.md) for attribution and review.
- Ask before installing system packages or making irreversible changes. Keep the product name,
  icon, version and license decisions with the owner. Leave sibling repositories untouched
  unless explicitly included. Use reference projects for ideas and respect asset licenses.
- In Zen, discuss, research and plan. Wait for explicit approval before execution.

## Architecture documentation

- Edit `ARCHITECTURE.md` only when the owner explicitly requests it. If the map becomes
  outdated, point out the affected paths and wait for approval before updating it.
- Keep the title, short introduction and directory tree with brief responsibility comments.
  Aim for about 120 lines. Leave out implementation details, workflows, reports and history.

## Place a change

1. Find the closest existing owner. Keep a single-use widget inside its screen and a
   feature-wide widget inside its feature. Move a control to `crates/shared/design/src/components/`
   only when two independent callers need the same behavior through a small, stable API.
   Follow the [shared code rules](crates/shared/README.md).
2. Keep entry points small. Compose widgets in the parent and keep the shared state there.
   Separate domain transitions from drawing.
3. Use private modules and narrow exports. Each internal dependency must point down a layer.
   Avoid cycles and catch-all helpers. Create an `app-*` crate with its first working use and tests.
4. Justify each dependency. Check existing dependencies and feature flags, prefer minimal
   features and declare versions in `[workspace.dependencies]`. Inherit workspace lints.
5. Use `app_brand` for identity, version and web origin. Keep `MACHINE_NAME` consistent with
   the desktop entry, Wayland ID and icon filename. Use OS directories for user data.
6. Remove obsolete code after checking its callers.
   Keep ideas in plans. Avoid empty crates, speculative abstractions and commented-out code.
7. Embed bundled artwork and audio through `app-assets` with paths relative to the asset
   category. Use `title_icon!` inside the title bar. See [asset conventions](crates/shared/README.md#bundled-assets).
   Keep generated files, package metadata and runtime paths with their owners.
8. Before creating or replacing an interface icon, search [the local reference library](assets/icons/reference/)
   by name and check the glyph's shape and orientation. Reuse suitable artwork when its license
   permits. If a match is missing, draw an original monochrome SVG with the same fine strokes,
   rounded corners, rounded line ends and optical spacing. Bundle only the selected SVGs.

## Component growth

- Keep a simple button in its panel. When a control develops its own interactions, such
  as a popup with keyboard navigation or a menu with selection state, give it a folder
  named after the control inside the owning panel. Keep the trigger, content and local
  state together. The parent places the control and handles actions that affect other views.
- Start with `mod.rs`. Split out state, styles, service integration or tests only when
  separating them makes the control easier to follow. See the
  [update control](crates/ui/src/ide/title_bar/right/update/) for an example.

## Architecture boundaries

- Preserve the modular monolith. Reuse existing modules and ask the owner before adding
  a top-level directory or changing established module boundaries.
- Under `crates/ui/src/`, keep application lifetime and routing in `App` (`app/`), cloud
  sync coordinators in `app/cloud_sync/`, panel composition and interactions in `Ide`
  (`ide/`) and first-run screens in `onboarding/`. Keep feature logic and storage with their owners.
- Keep egui in the desktop entry point, `crates/ui`, `crates/shared/design`,
  `crates/shared/window` and feature views. Keep engines and services free of UI dependencies.
- Keep launch in `main.rs`, native window behavior in `app-window` and saved choices in
  `app-preferences`. Place independent IDE capabilities in `crates/features/<name>/`.
- For an agreed future capability, add a short `future.md` to each reserved leaf folder.
  Explain its purpose, intended scope and any agreed boundaries. A marker does not
  authorize implementation. Replace it when approved work on that part begins.
- Route cross-feature requests through the application using public APIs. Keep services
  and shared crates independent of `app-ui` and feature implementations. Handle unavailable
  features gracefully. For example, chat must stay usable if a terminal request fails.

## Comments and formatting

- Write comments in English. Start files with attributes, imports or declarations. Use
  `//!` at the top only when the module needs context, and `///` for meaningful API contracts.
- Explain a decision, constraint, unit or edge case once, where it matters. Prefer one or
  two lines. Skip narration, obvious field descriptions and comments written just for agents.
  Keep phase numbers, dates and plans out of code.
- In longer files, separate major sections with a blank line and a short heading such as
  `// ----------------------------- MARK: Onboarding layout`. Avoid headings for individual
  functions, constants or small files.
- Use rustfmt by default. Reserve `#[rustfmt::skip]` for individual palettes or data tables
  where aligned columns help comparison. Keep related palettes in the same order and groups.
  Run `cargo fmt --check` across the workspace.

## Rust and presentation

- Use English in code and public technical docs. Use Rust naming conventions, descriptive
  `snake_case` files, `PascalCase` types and `SCREAMING_SNAKE_CASE` constants. Keep idiomatic
  `lib.rs`, `main.rs` and module entry points.
- Use `app-i18n` for user-facing strings. Use stable keys, complete messages and named values.
  Keep shared colors, typography, spacing and motion in `app-design`. Keep styles specific
  to a screen or control in its own module. Check contrast, keyboard focus, scaling, long
  translations, Chinese glyphs and reduced motion when relevant.
- For egui 0.38.1 implement `eframe::App::ui`. Place edge panels before the central panel.
  Prefer the pinned source in Cargo's registry for version-specific APIs. Reuse the window.
- For popups, menus and modals, separate pointer clicks (`clicked_by(PointerButton::Primary)`)
  from keyboard activation. Opening or dismissing with the pointer must not leave a focus ring
  on the trigger or move focus to an inner close button; transfer and restore focus only for
  keyboard navigation.
- Keep secrets, callback URLs with codes, raw tokens and user content out of logs, errors,
  screenshots, fixtures and plans. Keep credential handling inside account. Test with fakes.

## Performance and lifetime

- If a task must continue after a view closes, let a longer-lived owner manage it.
  For example, `App` keeps the update client alive when the title bar popup closes.
- Treat drawing as repeatable. Avoid per-frame I/O, spawning tasks from an idle render path or
  rebuilding fonts, textures and audio devices every frame.
- Start slow work on an event, off the UI thread. Return typed outcomes and wake egui with
  `ctx.request_repaint()` through a notification callback. Handle cancellation, retries,
  shutdown and late replies. Stop timers and release resources when their owner disappears.
- Defer optional services. Pause hidden animation and avoid continuous idle repaint. Explain
  added launch work, persistent memory and dependencies. Measure performance-sensitive changes
  in comparable release builds and identify any measurements still pending.
- Consider Linux, macOS and Windows. Isolate platform-specific code. Report platforms actually
  tested separately from compatibility inferred by reading source.

## Preserve behavior

- Before moving or deleting code or assets, check callers, re-exports, `include_bytes!`,
  `include_str!`, build scripts, platform flags, tests and packaging. A Linux build alone
  can miss resources used on other platforms.
- Check stored keys and file formats before renaming or moving types. Keep existing
  profiles readable and test restoration from the previous format when it changes.
- Preserve update verification and restart safeguards. When changing the update flow,
  test that a download continues after the popup closes.

## Visual inspection and token efficiency

- The owner handles routine visual inspection, including buttons, icons, colors, spacing,
  typography, hover effects and simple animations. Prefer code review and automated tests.
- Only generate, capture or inspect screenshots, recordings or rendered previews when
  the owner requests it or a complex visual or interaction issue requires it. Use the
  fewest images needed. Report any visual checks left to the owner.

## Validate from the workspace root

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
git diff --check
```

Use `cargo run` for desktop checks. For local web testing only, use
`APP_WEB_URL=http://localhost:3000 cargo run` with the development website running.
Account tests use local loopback sockets and simulated credentials.

Use `cargo run --release` for an optimized build. After an approved name or icon change,
the maintainer can refresh the Linux dock entry with `scripts/linux/install-desktop.sh` and
remove it with `scripts/linux/install-desktop.sh --remove`. For icon changes on macOS or Windows,
regenerate the PNG from [the master SVG](assets/app-icon/app-icon.svg) with `scripts/assets/app-icon.sh`.

Cover changed logic with focused tests. For UI work use automated checks for light and dark,
initial and minimum sizes, resize, keyboard navigation, pointer dismissal without lingering focus
rings and repeated interactions. For stateful flows check restart, offline behavior, cancellation and retry.
Distinguish automated checks from manual or live tests.

For performance comparisons, use the same machine and workload. Report cold and warm
starts separately when measuring startup. Report native package upgrades separately from
simulations and unpackaged runs. For documentation changes, check links and paths.
