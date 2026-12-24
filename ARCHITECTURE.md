# Chawpick IDE architecture

Chawpick is a modular monolith with shared tasks. A single native Rust application combines the workspace crates. Unimplemented features and sections are reserved with `future.md` files.

```plaintext
IDE/
├── Cargo.toml                         # Workspace members, dependencies and lints.
├── apps/
│   └── chawpick-ide/                  # Launch the window, detect packaging and relaunch.
├── crates/
│   ├── brand/                         # Product identity, version and service origins.
│   ├── i18n/                          # Language detection and translated messages.
│   ├── preferences/                   # Read and save user choices in settings.json.
│   ├── account/                       # Sign-in, credentials, session renewal and cached avatars.
│   ├── audio/                         # Music, sound effects and voice preview playback.
│   ├── voice/                         # Voice catalog, local availability, downloads and installation.
│   ├── update/                        # Discover, download, verify and install updates.
│   │
│   ├── shared/                        # Code reused across views and applications.
│   │   ├── assets/                    # Compile-time access to bundled artwork and audio.
│   │   ├── design/src/
│   │   │   ├── theme/                 # Shared colors, typography and dimensions.
│   │   │   │   └── accent.rs          # Accent colors for both themes and link styling.
│   │   │   ├── components/            # Reusable visual controls.
│   │   │   └── motion/                # Motion preferences and easing.
│   │   └── window/src/                # Native controls, resizing, saved layout and OS appearance.
│   │
│   ├── features/                      # IDE capabilities.
│   │   ├── terminal/
│   │   │   ├── engine/                # PTY processes and sessions.
│   │   │   └── ui/                    # Terminal rendering, input and tabs.
│   │   ├── chat/                      # Conversations and their view.
│   │   ├── git/                       # Repository operations and views.
│   │   ├── action_wheel/              # Reserved for wheel interaction in the workspace.
│   │   └── settings/src/              # Settings dialog (app-settings).
│   │       ├── lib.rs                 # Public Settings API.
│   │       ├── modal/
│   │       │   ├── mod.rs             # Compose the dialog, dismiss it and return focus.
│   │       │   ├── layout.rs          # Dialog size, sidebar width and close button position.
│   │       │   ├── style.rs           # Backdrop, panel surfaces, divider and close icon.
│   │       │   └── tests.rs           # Resize, scaling and pointer interaction.
│   │       ├── sidebar/               # Reserved for search and navigation.
│   │       ├── content/               # Reserved for the header and scrolling pane.
│   │       ├── components/            # Reserved for controls shared by settings sections.
│   │       └── sections/              # Reserved settings categories.
│   │           ├── keybindings/       # Agents, global shortcuts, Code and Zen.
│   │           ├── action_wheel/      # Editor, preview and activation.
│   │           ├── pet/               # Gallery, customization and behavior.
│   │           ├── appearance/        # Theme, accent, typography and motion.
│   │           ├── audio/             # Music, effects and voice.
│   │           ├── general/           # Language, startup and updates.
│   │           └── account/           # Profile and session.
│   │
│   └── ui/src/                        # Application UI and screen composition.
│       ├── lib.rs                     # App lifetime, navigation and service coordination.
│       ├── account.rs                 # Sign-in prompts and pending session states.
│       ├── onboarding/                # First-run flow, screens, scenes and widgets.
│       ├── test_support.rs            # UI test helpers and simulated audio.
│       └── ide/                       # IDE layout and panel placement.
│           ├── mod.rs                 # Compose the IDE and return user actions.
│           ├── title_bar/             # Compose the three regions and coordinate overlays.
│           │   ├── left/
│           │   │   ├── tools/         # Upload, settings and menu icons.
│           │   │   │   └── menu/      # Quick preferences and manual update checks.
│           │   │   │       ├── voice.rs  # Installed voices for the current language.
│           │   │   │       └── about/    # About window, technical details and artwork.
│           │   │   └── mode/          # Code and Zen selector.
│           │   ├── mid/               # Centered wordmark and expandable notch.
│           │   └── right/
│           │       ├── update/        # Update button, popup, progress and client integration.
│           │       ├── panels/        # Left, bottom and right panel toggles.
│           │       └── avatar/        # Profile picture, account menu and sign-out action.
│           ├── status_bar/            # Accent logo and offline indicator.
│           ├── panels/                # Panel visibility and layout order.
│           │   ├── left_panel/        # Item selection.
│           │   │   └── sidebar/       # Planned navigation and panel switching.
│           │   ├── right_panel/       # Details for the current selection.
│           │   └── bottom_panel/      # Resizable area below the central workspace.
│           └── workspace/             # Central area after the edge panels.
├── assets/                            # Application icons, artwork and bundled audio.
├── public/                            # Repository artwork and translated READMEs.
├── packaging/                         # Package targets and platform metadata.
├── scripts/                           # Asset generation, builds, release tooling and tests.
└── .github/workflows/                 # CI and release automation.
```

## Dependency direction

- The launcher starts `app-ui`. The UI coordinates services through their public APIs.
  Services and shared crates stay independent of `app-ui` and feature implementations.
- The launcher, UI, audio and voice crates use `app-assets` to embed individual files from
  `assets/`. Its build script resolves the root once for all callers. Decoding, rendering
  and playback stay with the callers.
- A feature view may use its own engine and shared controls. Route cross-feature work
  through the application so chat can handle an unavailable terminal.
- The title bar reports the settings gear activation to `Ide`, which keeps `app-settings`
  open over the workspace. The dialog returns focus to the gear when dismissed.
- The [wheel editor](crates/features/settings/src/sections/action_wheel/editor/future.md)
  is reserved for assigning actions. The [workspace wheel](crates/features/action_wheel/future.md)
  will handle selection and route commands through the application independently of the dialog.
- The title bar owns the update popup. `App` keeps the client alive when the popup
  closes. The update engine owns package verification and installation.
- The quick menu sends accent and voice selections through `Ide` to `App`.
  `App` maps the saved accent to the design theme. The voice submenu queries
  `app-voice` off the UI thread and drops its receiver on close. The About window
  stays open independently of the menu through [app-window](crates/shared/window/src/dialog.rs).

See [AGENTS.md](AGENTS.md) for change rules and [shared code](crates/shared/README.md)
for when to promote a component.
