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
│   ├── preferences/                   # Device preferences and per-account local profiles.
│   ├── account/                       # Sign-in, credentials, session renewal and cached avatars.
│   ├── audio/                         # Music, sound effects and voice preview playback.
│   ├── voice/                         # Voice catalog, local availability, downloads and installation.
│   ├── update/                        # Discover, download, verify and install updates.
│   │
│   ├── shared/                        # Code reused across views and applications.
│   │   ├── assets/                    # Compile-time access to bundled artwork, fonts and audio.
│   │   ├── design/src/
│   │   │   ├── theme/                 # Shared colors, typography and dimensions.
│   │   │   │   ├── accent.rs          # Accent colors for both themes and link styling.
│   │   │   │   └── fonts.rs           # Bundled faces, preview families and IDE text styles.
│   │   │   ├── components/            # Reusable visual controls, monochrome SVG renderer and notice cards.
│   │   │   └── motion/                # Motion preferences and easing.
│   │   ├── tasks/                     # Planned shared background jobs and cancellation.
│   │   └── window/src/                # Native controls, resizing, saved layout, OS appearance and connectivity.
│   │
│   ├── features/                      # IDE capabilities.
│   │   ├── agents/chat/               # Planned conversation state and agent sessions.
│   │   ├── development/               # Planned UI-independent engines.
│   │   │   ├── project/               # Local session, file tree, operations and persistence.
│   │   │   ├── editor/                # Document buffers, edits and undo history.
│   │   │   ├── search/                # Project queries and incremental results.
│   │   │   └── git/                   # Repository operations and change notifications.
│   │   ├── terminal/                  # Planned terminal support.
│   │   │   ├── engine/                # PTY processes and sessions.
│   │   │   └── ui/                    # Terminal rendering, input and tabs.
│   │   └── toolbox/
│   │       ├── action_wheel/          # Workspace radial menu (app-action-wheel).
│   │       └── mini_apps/             # Independent Mini Apps.
│   │           ├── notes/             # Local Markdown editor and storage (app-notes).
│   │           ├── photopick/         # Planned image editing.
│   │           ├── compare_code/      # Planned source code comparison.
│   │           ├── cordpick/          # Planned communication and screen sharing.
│   │           └── share_code/        # Planned code image export.
│   │
│   └── ui/src/                        # Application UI and screen composition.
│       ├── lib.rs                     # Public App and window exports.
│       ├── app/                       # App lifetime, navigation and service coordination.
│       │   ├── account.rs             # Sign-in prompts and pending session states.
│       │   ├── connectivity.rs        # Connectivity tracking and recovery events per account.
│       │   ├── profile.rs             # Profile loading, workspace preparation and sign-out.
│       │   ├── voice.rs               # Voice errors and background recovery.
│       │   └── cloud_sync/            # Background sync for the active profile.
│       │       ├── controls_keymaps/  # Shortcuts, action wheels and conflict review.
│       │       ├── notes/             # Note uploads and downloads.
│       │       └── appearance/        # Planned appearance preferences across devices.
│       ├── onboarding/                # First-run flow, screens, scenes and widgets.
│       ├── test_support.rs            # UI test helpers and simulated audio.
│       └── ide/                       # IDE layout and panel placement.
│           ├── mod.rs                 # Compose the IDE and return user actions.
│           ├── title_bar/             # Compose the three regions and coordinate overlays.
│           │   ├── left/
│           │   │   ├── tools/         # Radar, settings and quick menu.
│           │   │   │   ├── radar/
│           │   │   │   │   ├── mod.rs             # Trigger and popup lifetime.
│           │   │   │   │   ├── popup/             # Pinning, readings and options.
│           │   │   │   │   ├── charts/            # Recent readings for pinned metrics.
│           │   │   │   │   ├── style.rs           # Header, depth contours and dividers.
│           │   │   │   │   ├── tests.rs           # Layout, keyboard and pointer interactions.
│           │   │   │   │   └── engine/src/        # app-radar, independent of egui.
│           │   │   │   │       ├── lib.rs         # Public readings and monitor API.
│           │   │   │   │       ├── monitor.rs     # Worker, subscriptions and notifications.
│           │   │   │   │       ├── history.rs     # One minute of in-memory samples.
│           │   │   │   │       ├── sensors/       # CPU, memory, GPU, temperature, disk, network and battery.
│           │   │   │   │       └── platform/      # System volume selection and free space.
│           │   │   │   ├── settings/src/          # Settings dialog (app-settings).
│           │   │   │   │   ├── lib.rs             # Public Settings API.
│           │   │   │   │   ├── modal/
│           │   │   │   │   │   ├── mod.rs         # Compose the dialog, dismiss it and return focus.
│           │   │   │   │   │   ├── layout.rs      # Dialog size, sidebar width and close button position.
│           │   │   │   │   │   ├── style.rs       # Backdrop, panel surfaces, divider and close icon.
│           │   │   │   │   │   └── tests.rs       # Resize, scaling and pointer interaction.
│           │   │   │   │   ├── sidebar/           # Search, expanded categories and scroll targets.
│           │   │   │   │   ├── content/           # Heading, scrolling pane and section state.
│           │   │   │   │   ├── components/        # Local icons, surfaces and accent lighting.
│           │   │   │   │   └── sections/          # Category registry and settings controls.
│           │   │   │   │       ├── keybindings/   # Agent and global shortcuts, including Mini Apps.
│           │   │   │   │       ├── action_wheel/  # Editor, preview and activation.
│           │   │   │   │       ├── pet/           # Gallery, customization and behavior.
│           │   │   │   │       ├── appearance/    # Theme, accent, typography and motion.
│           │   │   │   │       ├── audio/         # Music, effects and voice.
│           │   │   │   │       ├── chat/          # Send shortcut preview for the open dialog.
│           │   │   │   │       ├── general/       # Language, startup and updates.
│           │   │   │   │       └── account/       # Profile and session.
│           │   │   │   └── menu/      # Quick preferences and manual update checks.
│           │   │   │       ├── picker/   # Language and installed voice submenus.
│           │   │   │       └── about/    # About window, technical details and artwork.
│           │   │   └── mode/          # Code and Zen selector.
│           │   ├── mid/               # Centered wordmark and expandable notch.
│           │   └── right/
│           │       ├── update/        # Update button, popup, progress and client integration.
│           │       ├── panels/        # Left, bottom and right panel toggles.
│           │       └── avatar/        # Profile picture, account menu and sign-out action.
│           ├── radar.rs               # Metric labels, values, icons and popup frame for both bars.
│           ├── status_bar/            # Accent logo, pinned readings and notification controls.
│           │   ├── notifications/     # Bell badge, notification center, read state and floating notices.
│           │   ├── radar_pin/         # Pinned readings, unpin menu and overflow summary.
│           │   └── start_menu/        # Mini Apps button, pins and recent applications.
│           │       ├── catalog.rs     # Application identities, labels and artwork.
│           │       ├── icons.rs       # Color SVG rendering and texture cache.
│           │       ├── style.rs       # Popup surface and dotted placeholders.
│           │       ├── popup/         # All apps list and the two rows of shortcuts.
│           │       └── modal/         # Shared modal surface, dismissal and focus.
│           ├── panels/                # Visibility, sizing and interchangeable side panels.
│           │   ├── panel_agents/      # Placeholder selection list, left by default.
│           │   │   └── sidebar/       # Planned navigation and panel switching.
│           │   ├── panel_explorer/    # Placeholder selection details, right by default.
│           │   │   ├── activity_bar/  # Planned view switcher.
│           │   │   ├── project_view/  # Planned file tree and file actions.
│           │   │   ├── search_view/   # Planned search controls and results.
│           │   │   └── git_view/      # Planned source control view.
│           │   └── panel_bottom/      # Resizable area below the central workspace.
│           └── workspace/             # Central area, currently showing the selected item.
│               ├── welcome/           # Planned folder opening and recent projects.
│               ├── empty/             # Planned artwork for projects without an open document.
│               └── code_editor/       # Planned document rendering and editing controls.
├── assets/                            # Application icons, artwork and bundled audio.
├── public/                            # Repository artwork and translated READMEs.
├── packaging/                         # Package targets and platform metadata.
├── scripts/                           # Asset generation, builds, release tooling and tests.
└── .github/workflows/                 # CI and release automation.
```
