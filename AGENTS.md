# Working on Chawpick IDE

This repository contains a native Rust desktop application using egui/eframe 0.38.1.
Read [ARCHITECTURE.md](ARCHITECTURE.md) for dependency direction and module ownership.
Check the actual code and Cargo manifests before assuming a planned module exists.

## Work with the owner

- “Te leo”, “I read you”, requests for an opinion or review, and similar discussion prompts
  mean analysis only. Present findings and wait for an explicit go-ahead before editing.
- Work one agreed step at a time. A plan describes future work. Implement only the authorized
  scope. Preserve accepted behavior, text, visuals, timing and unrelated working-tree changes.
- When working from a local plan, read the relevant step. Keep future steps pending until
  requested. Report the files touched, checks actually run, remaining risks and next decision.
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

## Place a change

1. Find the closest existing owner. Keep a single-use widget inside its screen, a feature-wide
   widget inside its feature and a reusable control in UI components. Promote on actual reuse.
2. Keep entry points small. Compose widgets in the parent and keep the shared state there.
   Separate domain transitions from drawing. Keep egui in `crates/ui` and the desktop entry point.
3. Use private modules and narrow exports. Each internal dependency must point down a layer.
   Avoid cycles and catch-all helpers. Create an `app-*` crate with its first working use and tests.
4. Justify each dependency. Check existing dependencies and feature flags, prefer minimal
   features and declare versions in `[workspace.dependencies]`. Inherit workspace lints.
5. Use `app_brand` for identity, version and web origin. Keep `MACHINE_NAME` consistent with
   the desktop entry, Wayland ID and icon filename. Use OS directories for user data.
6. Update architecture when boundaries change. Remove obsolete code after checking its callers.
   Keep ideas in plans. Avoid empty crates, speculative abstractions and commented-out code.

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
- Keep user-facing strings localizable. Use stable keys, complete messages and named values.
  Keep colors, typography, spacing and motion in the UI theme. Check contrast, keyboard focus,
  scaling, long translations, Chinese glyphs and reduced motion when relevant.
- For egui 0.38.1 implement `eframe::App::ui`. Place edge panels before the central panel.
  Prefer the pinned source in Cargo's registry for version-specific APIs. Reuse the window.
- Keep secrets, callback URLs with codes, raw tokens and user content out of logs, errors,
  screenshots, fixtures and plans. Keep credential handling inside account. Test with fakes.

## Performance and lifetime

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

Cover changed logic with focused tests. For UI work check light and dark, initial and minimum
sizes, resize, keyboard navigation and repeated interactions. For stateful flows check restart,
offline behavior, cancellation and retry. Distinguish automated checks from manual or live tests.
