# Chawpick IDE architecture

Chawpick is a modular monolith with shared tasks. A single native Rust application combines the workspace crates. Unimplemented features and sections are reserved with future.md files.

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
│   │   │   │   └── syntax/                      # Code styles for the editor and settings previews.
│   │   │   │       ├── roles.rs                 # Map language and capture names to text styles.
│   │   │   │       ├── surfaces.rs              # Editor surfaces, whitespace and indentation guides.
│   │   │   │       └── palettes/                # Blue, orange and green variants for dark and light modes.
│   │   │   ├── components/                      # Reusable controls, SVG rendering and notices.
│   │   │   └── motion/                          # Motion preferences and easing.
│   │   ├── lines/                               # Line insertion and LF or CRLF handling.
│   │   ├── tasks/                               # Background job priorities and cancellation.
│   │   └── window/
│   │       ├── src/                             # Native controls, window state, appearance and connectivity.
│   │       │   ├── dialog.rs                    # Secondary dialog windows and focus.
│   │       │   └── file_drop.rs                 # Native file drops and Wayland event integration.
│   │       └── vendor/smithay-clipboard/        # Wayland clipboard and URI drops.
│   │
│   ├── features/                                # IDE capabilities.
│   │   ├── agents/
│   │   │   ├── chat/                            # Planned conversations and agent sessions.
│   │   │   └── cli/                             # CLI discovery, installs and updates (app-agents-cli).
│   │   ├── development/                         # UI-independent development engines.
│   │   │   ├── project/src/                     # Local project engine (app-project).
│   │   │   │   ├── lib.rs                       # Public session, tree and file operation APIs.
│   │   │   │   ├── session.rs                   # Active root, profile lifecycle and pending requests.
│   │   │   │   ├── tasks.rs                     # Background folder opens and branch reads.
│   │   │   │   ├── tree/                        # Lazy listings, natural ordering and change reconciliation.
│   │   │   │   ├── files/                       # File reads, version checks and atomic saves.
│   │   │   │   ├── watch/                       # Changes to loaded folders and open files.
│   │   │   │   ├── operations/                  # Create, rename, copy, move and trash.
│   │   │   │   ├── history/                     # Recent projects for the active profile.
│   │   │   │   ├── persistence/                 # Saved project sessions and per-root explorer state.
│   │   │   │   └── storage.rs                   # Native paths and local state file I/O.
│   │   │   ├── editor/src/                      # Document sessions and active document (app-editor).
│   │   │   │   ├── document/                    # Text buffers, snapshots, revisions and line indexing.
│   │   │   │   │   ├── editing/                 # Text edits, undo, redo and search.
│   │   │   │   │   └── syntax/                  # Highlight ranges, scopes, symbols and typing rules.
│   │   │   │   │       ├── analyzer.rs          # Incremental parsing and grammar cache.
│   │   │   │   │       └── languages/           # Language detection, grammars and highlight queries.
│   │   │   │   └── persistence/                 # Local sessions and recovery drafts.
│   │   │   ├── search/                          # Planned project queries and incremental results.
│   │   │   └── git/                             # Planned repository operations and change notifications.
│   │   ├── terminal/                            # PTY sessions, shells and emulation (app-terminal).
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
│       ├── build.rs                             # Generate the shared file and folder icon catalog.
│       └── src/
│           ├── lib.rs                           # Public App and window exports.
│           ├── app/                             # App lifetime, navigation and service coordination.
│           │   ├── account.rs                   # Sign-in prompts and pending session states.
│           │   ├── connectivity.rs              # Connectivity tracking and recovery events per account.
│           │   ├── profile.rs                   # Profile loading, workspace preparation and sign-out.
│           │   ├── project.rs                   # Project action dispatch and restart readiness.
│           │   ├── terminal.rs                  # Project-bound terminal sessions and panel actions.
│           │   ├── terminal/                    # Agent launches, CLI update jobs and close confirmation.
│           │   ├── editor.rs                    # Open documents and coordinate editor requests.
│           │   ├── editor/                      # Analysis, saves, external changes, recovery and closing.
│           │   ├── voice.rs                     # Voice errors and background recovery.
│           │   └── cloud_sync/                  # Background sync for the active profile.
│           │       ├── controls_keymaps/        # Shortcuts, action wheels and conflict review.
│           │       ├── notes/                   # Note uploads and downloads.
│           │       └── appearance/              # Planned appearance preferences across devices.
│           ├── onboarding/                      # First-run flow, screens and scenes.
│           │   └── widgets/                     # Controls shared across onboarding screens.
│           │       ├── audio_controls/          # Music and animation playback controls.
│           │       └── navigation/              # Back and Continue buttons and keyboard navigation.
│           ├── test_support.rs                  # UI test helpers and simulated audio.
│           └── ide/                             # IDE layout and panel placement.
│               ├── mod.rs                       # Compose the IDE and return user actions.
│               ├── shortcuts.rs                 # Global and workspace shortcut handling.
│               ├── components/                  # Visual components shared across IDE regions.
│               │   ├── file_icons/              # Icon lookup, contrast and caching for the tree and tabs.
│               │   ├── radar/                   # Metric labels, values, icons and popup frame for both bars.
│               │   ├── slanted_tab/             # Tab geometry and accent shared by the bars and editor.
│               │   ├── svg/                     # Monochrome IDE artwork and icon painting.
│               │   └── terminal_surface/        # Shared terminal rendering, input and selection.
│               ├── title_bar/                   # Compose the three regions and coordinate overlays.
│               │   ├── left/
│               │   │   ├── tools/               # Radar, settings and quick menu.
│               │   │   │   ├── radar/           # Metric popup, pinning and charts.
│               │   │   │   │   └── engine/src/  # System readings and history (app-radar).
│               │   │   │   ├── settings/src/    # Settings dialog (app-settings).
│               │   │   │   │   ├── modal/       # Dialog layout, dismissal and focus.
│               │   │   │   │   └── sections/    # Preferences, shortcuts and account controls.
│               │   │   │   └── menu/            # Quick preferences, About and update checks.
│               │   │   └── mode/                # CODE and ZEN selector with a shared toggle shortcut.
│               │   ├── mid/                     # Centered wordmark and expandable notch.
│               │   └── right/
│               │       ├── update/              # Update button, popup, progress and client integration.
│               │       ├── panels/              # Left, bottom and right panel toggles.
│               │       └── avatar/              # Profile picture, account menu and sign-out action.
│               ├── status_bar/                  # Accent logo, pinned readings and notification controls.
│               │   ├── notifications/           # Bell badge, notification center, read state and floating notices.
│               │   ├── radar_pin/               # Pinned readings, unpin menu and overflow summary.
│               │   └── start_menu/              # Mini Apps catalog, pins, recent apps and modal.
│               ├── panels/                      # Visibility, sizing and interchangeable side panels.
│               │   ├── panel_agents/            # Agent panel and mode-specific views.
│               │   │   ├── code/                # Agent launcher and active CLI session in CODE.
│               │   │   │   ├── agent_launcher/  # Agent buttons and custom CLI entry.
│               │   │   │   └── session_bar/     # Agent session selector and actions.
│               │   │   ├── cli_updates/         # CLI update notices, count and progress.
│               │   │   ├── sidebar/             # ZEN thread creation and selection.
│               │   │   └── zen/                 # Central ZEN thread placeholder.
│               │   ├── panel_explorer/          # Explorer view selection and headings, on the right by default.
│               │   │   ├── activity_bar/        # Files, Source Control and Search tabs with shortcut hints.
│               │   │   ├── project_view/        # Virtualized file tree and project actions.
│               │   │   │   ├── header/          # New file and folder buttons, refresh and collapse menu.
│               │   │   │   ├── rows.rs          # Expanded branches and visible row order.
│               │   │   │   ├── selection.rs     # Navigation, selection and scroll position.
│               │   │   │   ├── guides.rs        # Tree connectors and selection guides.
│               │   │   │   ├── context_menu/    # Commands for entries and empty tree space.
│               │   │   │   ├── inline_edit/     # Create and rename fields.
│               │   │   │   └── transfer/        # Clipboard, progress and trash confirmation.
│               │   │   ├── search_view/         # Planned search controls and results.
│               │   │   └── git_view/            # Planned Git status and repository actions.
│               │   └── panel_bottom/            # Resizable area below the central workspace.
│               │       └── terminal_view/       # Shell session layout and active terminal.
│               │           ├── terminal_bar/    # Terminal controls and session actions.
│               │           ├── session_list/    # Shell session selection and closing.
│               │           └── shell_picker/    # Installed shell selector.
│               └── workspace/                   # Central view, opening status and recovery actions.
│                   ├── welcome/                 # Folder picker, drop target and recent projects.
│                   ├── empty/                   # Open project with no document selected.
│                   └── code_editor/             # Editor layout, focus and per-document view state.
│                       ├── components/          # Tabs, breadcrumbs, search, menus and minimap.
│                       ├── input/               # Commands, keyboard, pointer and selection.
│                       ├── renderer/            # Visible text, gutter, sticky headers, guides and caret.
│                       └── tests/               # Editing, navigation, rendering, search and theme tests.
├── assets/                                      # Artwork, fonts and audio.
│   ├── app-icon/                                # Native window, desktop and installer icons.
│   ├── icons/                                   # Interface and filesystem icons.
│   │   ├── filesystem/                          # File and folder SVGs and association manifest.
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
