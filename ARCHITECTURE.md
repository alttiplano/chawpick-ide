# Chawpick IDE architecture

Chawpick is a native Rust application organized as a modular monolith. The desktop UI coordinates services and feature engines through their public APIs. A `future.md` file marks a reserved module.

```plaintext
IDE/
├── Cargo.toml                                   # Workspace members, dependencies and lints.
├── apps/
│   └── chawpick-ide/                            # Launch the window, detect packaging and relaunch.
├── crates/
│   ├── brand/                                   # Product identity, version and service origins.
│   ├── i18n/                                    # Language detection and translated messages.
│   ├── preferences/                             # Device preferences and per-account local profiles.
│   ├── account/                                 # Sign-in, credentials, session renewal and cached avatars.
│   ├── audio/                                   # Music, sound effects and voice preview playback.
│   ├── voice/                                   # Voice catalog, local availability, downloads and installation.
│   ├── update/                                  # Discover, download, verify and install updates.
│   │
│   ├── shared/                                  # Code reused across views and applications.
│   │   ├── assets/                              # Compile-time access to bundled artwork, fonts and audio.
│   │   ├── design/src/
│   │   │   ├── theme/                           # Palettes, accents, fonts and dimensions.
│   │   │   ├── components/                      # Reusable controls, SVG rendering and notices.
│   │   │   └── motion/                          # Motion preferences and easing.
│   │   ├── tasks/                               # Planned shared background jobs and cancellation.
│   │   └── window/
│   │       ├── src/                             # Native controls, window state, appearance and connectivity.
│   │       │   ├── dialog.rs                    # Secondary dialog windows and focus.
│   │       │   └── file_drop.rs                 # Native file drops and Wayland event integration.
│   │       └── vendor/smithay-clipboard/        # Wayland clipboard and URI drops.
│   │
│   ├── features/                                # IDE capabilities.
│   │   ├── agents/chat/                         # Planned conversation state and agent sessions.
│   │   ├── development/                         # UI-independent development engines.
│   │   │   ├── project/src/                     # Local project engine (app-project).
│   │   │   │   ├── lib.rs                       # Public session, tree and file operation APIs.
│   │   │   │   ├── session.rs                   # Active root, profile lifecycle and pending requests.
│   │   │   │   ├── tasks.rs                     # Background folder opens and branch reads.
│   │   │   │   ├── tree/                        # Lazy listings, natural ordering and change reconciliation.
│   │   │   │   ├── watch/                       # Filesystem events for loaded folders.
│   │   │   │   ├── operations/                  # Create, rename, copy, move and trash.
│   │   │   │   ├── history/                     # Recent projects for the active profile.
│   │   │   │   ├── persistence/                 # Saved project sessions and per-root explorer state.
│   │   │   │   └── storage.rs                   # Native paths and local state file I/O.
│   │   │   ├── editor/                          # Planned document buffers, edits and undo history.
│   │   │   ├── search/                          # Planned project queries and incremental results.
│   │   │   └── git/                             # Planned repository operations and change notifications.
│   │   ├── terminal/                            # Planned terminal support.
│   │   │   ├── engine/                          # Planned PTY processes and sessions.
│   │   │   └── ui/                              # Planned terminal rendering, input and tabs.
│   │   └── toolbox/
│   │       ├── action_wheel/                    # Workspace radial menu (app-action-wheel).
│   │       └── mini_apps/                       # Independent Mini Apps.
│   │           ├── notes/                       # Local Markdown editor and storage (app-notes).
│   │           ├── photopick/                   # Planned image editing.
│   │           ├── compare_code/                # Planned source code comparison.
│   │           ├── cordpick/                    # Planned communication and screen sharing.
│   │           └── share_code/                  # Planned code image export.
│   │
│   └── ui/                                      # Desktop application UI (app-ui).
│       ├── build.rs                             # Generate the explorer icon catalog from its manifest.
│       └── src/
│           ├── lib.rs                           # Public App and window exports.
│           ├── app/                             # App lifetime, navigation and service coordination.
│           │   ├── account.rs                   # Sign-in prompts and pending session states.
│           │   ├── connectivity.rs              # Connectivity tracking and recovery events per account.
│           │   ├── profile.rs                   # Profile loading, workspace preparation and sign-out.
│           │   ├── project.rs                   # Project action dispatch and restart readiness.
│           │   ├── voice.rs                     # Voice errors and background recovery.
│           │   └── cloud_sync/                  # Background sync for the active profile.
│           │       ├── controls_keymaps/        # Shortcuts, action wheels and conflict review.
│           │       ├── notes/                   # Note uploads and downloads.
│           │       └── appearance/              # Planned appearance preferences across devices.
│           ├── onboarding/                      # First-run flow, screens, scenes and widgets.
│           ├── test_support.rs                  # UI test helpers and simulated audio.
│           └── ide/                             # IDE layout and panel placement.
│               ├── mod.rs                       # Compose the IDE and return user actions.
│               ├── shortcuts.rs                 # Workspace shortcuts and close-project command.
│               ├── svg.rs                       # Monochrome IDE artwork and icon painting.
│               ├── title_bar/                   # Compose the three regions and coordinate overlays.
│               │   ├── left/
│               │   │   ├── tools/               # Radar, settings and quick menu.
│               │   │   │   ├── radar/           # Metric popup, pinning and charts.
│               │   │   │   │   └── engine/src/  # System readings and history (app-radar).
│               │   │   │   ├── settings/src/    # Settings dialog (app-settings).
│               │   │   │   │   ├── modal/       # Dialog layout, dismissal and focus.
│               │   │   │   │   └── sections/    # Preferences, shortcuts and account controls.
│               │   │   │   └── menu/            # Quick preferences, About and update checks.
│               │   │   └── mode/                # Code and Zen selector.
│               │   ├── mid/                     # Centered wordmark and expandable notch.
│               │   └── right/
│               │       ├── update/              # Update button, popup, progress and client integration.
│               │       ├── panels/              # Left, bottom and right panel toggles.
│               │       └── avatar/              # Profile picture, account menu and sign-out action.
│               ├── radar.rs                     # Metric labels, values, icons and popup frame for both bars.
│               ├── status_bar/                  # Accent logo, pinned readings and notification controls.
│               │   ├── notifications/           # Bell badge, notification center, read state and floating notices.
│               │   ├── radar_pin/               # Pinned readings, unpin menu and overflow summary.
│               │   └── start_menu/              # Mini Apps catalog, pins, recent apps and modal.
│               ├── panels/                      # Visibility, sizing and interchangeable side panels.
│               │   ├── panel_agents/            # Placeholder selection list, left by default.
│               │   │   └── sidebar/             # Planned navigation and panel switching.
│               │   ├── panel_explorer/          # Project navigation, on the right by default.
│               │   │   ├── activity_bar/        # Active Files tab and inactive Search tab.
│               │   │   ├── project_view/        # Virtualized file tree and project actions.
│               │   │   │   ├── header/          # Refresh and collapse menu.
│               │   │   │   ├── rows.rs          # Expanded branches and visible row order.
│               │   │   │   ├── selection.rs     # Navigation, selection and scroll position.
│               │   │   │   ├── guides.rs        # Tree connectors and selection guides.
│               │   │   │   ├── icons/           # Icon resolution, contrast and texture cache.
│               │   │   │   ├── context_menu/    # File and folder commands.
│               │   │   │   ├── inline_edit/     # Create and rename fields.
│               │   │   │   └── transfer/        # Clipboard, progress and trash confirmation.
│               │   │   ├── search_view/         # Planned search controls and results.
│               │   │   └── git_view/            # Planned source control view.
│               │   └── panel_bottom/            # Resizable area below the central workspace.
│               └── workspace/                   # Central view, opening status and recovery actions.
│                   ├── welcome/                 # Folder picker, drop target and recent projects.
│                   ├── empty/                   # Open project with no document selected.
│                   └── code_editor/             # Planned document rendering and editing controls.
├── assets/                                      # Artwork, fonts and audio.
│   ├── app-icon/                                # Native window, desktop and installer icons.
│   ├── icons/                                   # Interface icons and explorer artwork.
│   │   ├── explorer/                            # File and folder SVGs and association manifest.
│   │   ├── layout/                              # Icons grouped by the component that displays them.
│   │   │   ├── panels/                          # Controls for the agents, explorer and bottom panels.
│   │   │   ├── status-bar/                      # Notification bell.
│   │   │   └── title-bar/                       # Left-side tools and right-side panel toggles.
│   │   ├── notifications/                       # Notice states and actions.
│   │   └── reference/                           # Source font, glyph names and artwork references.
│   └── logos/                                   # Product and agent branding.
│       ├── ai/                                  # Agent SVGs and glass PNGs for onboarding.
│       ├── chawpick/                            # Chawpick symbol (mark.svg) and name (wordmark.svg).
│       └── mini-apps/                           # Mini App logos for the start menu.
├── public/                                      # Repository artwork and translated READMEs.
├── packaging/                                   # Package targets and platform metadata.
├── scripts/                                     # Asset generation, builds, release tooling and tests.
└── .github/workflows/                           # CI and release automation.
```
