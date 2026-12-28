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
│   │   └── window/src/                # Native controls, resizing, saved layout, OS appearance and connectivity.
│   │
│   ├── features/                      # IDE capabilities.
│   │   ├── terminal/
│   │   │   ├── engine/                # PTY processes and sessions.
│   │   │   └── ui/                    # Terminal rendering, input and tabs.
│   │   ├── chat/                      # Conversations and their view.
│   │   ├── git/                       # Repository operations and views.
│   │   ├── mini_apps/                 # Independent Mini Apps.
│   │   │   ├── notes/                 # Local Markdown editor and storage (app-notes).
│   │   │   ├── photopick/             # Image editing.
│   │   │   ├── compare_code/          # Source code comparison.
│   │   │   ├── cordpick/              # Communication and screen sharing.
│   │   │   └── share_code/            # Code image export.
│   │   └── action_wheel/              # Workspace radial menu (app-action-wheel).
│   │
│   └── ui/src/                        # Application UI and screen composition.
│       ├── lib.rs                     # App lifetime, navigation and service coordination.
│       ├── account.rs                 # Sign-in prompts and pending session states.
│       ├── connectivity.rs            # Debounced connectivity tracking and recovery events per account.
│       ├── control_sync.rs            # Per-session scheduling and background controls exchange.
│       ├── voice.rs                   # Voice errors and background recovery for the active account.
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
- The launcher, UI, settings, design, audio and voice crates use `app-assets` to embed individual files from
  `assets/`. Its build script resolves the root once for all callers. Decoding, rendering
  and playback stay with the callers.
- A feature view may use its own engine and shared controls. Route cross-feature work
  through the application so chat can handle an unavailable terminal.
- The [Mini Apps launcher](crates/ui/src/ide/status_bar/start_menu/mod.rs) keeps pins and recent
  selections for the current IDE session. Selecting an app closes the launcher and passes its
  identity and the opener to `Ide`, which owns a single [modal](crates/ui/src/ide/status_bar/start_menu/modal/mod.rs).
  Only Notes can be opened and pinned. The remaining catalog entries are disabled.
  The modal owns the frame, app icon, dismissal and focus restoration.
  The [catalog](crates/ui/src/ide/status_bar/start_menu/catalog.rs) embeds the [logos](assets/icons/mini-apps-logos/)
  through `app-assets`. The launcher uses `resvg` for gradients, clipping and symbols, caching each
  logo at the list and tile resolutions on demand. Other IDE icons retain the monochrome renderer.
- [`app-notes`](crates/features/mini_apps/notes/src/lib.rs) owns the editor, preview, note list
  and storage. When a saved profile opens, its worker loads local notes in the background
  to prepare the download index. The cloud button shows whether a note has local changes
  available to upload. Only save and sync errors reach the bell from Notes. The active profile
  keeps these buffers in memory. A temporary profile opens the editor on demand.
  Closing the modal flushes pending changes and clears undo and redo for every Markdown
  editor used since opening. Switching notes preserves their separate histories. Cursor
  and scroll positions survive closing the modal. Signing out drops the instance and
  drains the writer. Temporary profiles keep notes in memory and offer explicit export.
  Markdown is the source of truth. `pulldown-cmark` supplies text and task byte offsets.
  Preview never fetches linked resources. `rfd` opens native Markdown import and export
  dialogs on demand. Import creates a local copy and never writes back to the original.
  Each entry under `notes/<id>/` contains versioned `metadata.json` and UTF-8 `content.md`.
  The optional metadata name is independent of Markdown. Imported notes take their initial
  name from the Markdown filename when available; legacy notes and unnamed imports derive
  an initial name from the first nonempty line, stripping task syntax. The empty state
  and header share one naming popup anchored to the header's create button.
  One worker per open profile holds the last saved name and text
  for comparison under a file lock. It stages new directories, atomically replaces content
  and forks a copy on a concurrent edit. Edits queue after 500 ms idle or on navigation.
  A note's local revision advances on content and name edits. Older metadata defaults to
  revision zero. This counter is private to the local note and cannot order edits across devices.
  Create and import save to disk automatically. Local writes never confirm a cloud save.
  The [cloud button](crates/features/mini_apps/notes/src/cloud.rs) requests one immutable
  snapshot. The writer verifies the local ID and saves it before [Ide](crates/ui/src/ide/note_sync.rs)
  hands it to the [session client](crates/account/src/session/notes.rs) for a conditional PUT.
  Closing the modal leaves the request running. Reconnection never submits or retries notes.
  The optional cloud receipt records the confirmed local and server revisions and a SHA-256
  digest of the submitted name and Markdown. Restoring both exactly clears the pending
  upload even when the local revision has advanced. The editor caches this comparison
  and the writer checks the on-disk content again before applying a newer download.
  On a conflict, the client reads that note again. If the content differs, the local writer
  saves the local buffer under a fresh ID before updating the original from the server.
  Queued edits and undo history follow the copy. Uploading it requires another button press.
  A successful deletion removes the local files and keeps the note in memory for recovery
  until the modal closes. The five-second undo action restores the latest deletion.
  The trash view can restore any entry with its ID and a unique name. Closing the modal also
  discards recovery for deletes still in flight. Local files are plain text. Deletion
  only affects this device. The feature never handles credentials or makes HTTP requests.
- [Note downloads](crates/ui/src/ide/note_sync/download.rs) run on profile entry and
  reconnection. The [session client](crates/account/src/session/notes.rs) validates each
  page of up to 50 summaries, follows increasing cursors and fetches missing or newer
  Markdown bodies. The receiver bounds the backlog and waits for each local write.
  Replacements wait until the Notes dialog closes. IDs with unsent edits stay local until
  the next manual upload can check for conflicts. The writer rechecks disk contents and
  receipts under the profile lock. An empty page or a failed request never deletes files.
  Retry uses the revisions already saved, and sign-out detaches the profile's receiver.
- `App` owns one [Radar monitor](crates/ui/src/ide/title_bar/left/tools/radar/engine/src/monitor.rs).
  `Ide` passes the same readings to the dropdown and the [status bar](crates/ui/src/ide/status_bar/radar_pin/mod.rs).
  While the workspace is visible, a worker samples all metrics with Radar open and only pinned metrics
  with it closed. It stops when there are no consumers. Samples stay in memory. Only the
  [pin selection, chart visibility and refresh interval](crates/preferences/src/radar.rs) go to `device.json`.
  The engine uses `sysinfo` for hardware and process counters and `starship-battery` for charge.
  Free space refers to the system volume. Unix uses the existing `rustix` filesystem API.
- [`app-settings`](crates/ui/src/ide/title_bar/left/tools/settings/Cargo.toml) is a separate workspace
  crate alongside the title bar tools. `Ide` owns the dialog and opens it from the gear or the action wheel.
  The dialog returns focus to its opener when dismissed.
- The [settings sections](crates/ui/src/ide/title_bar/left/tools/settings/src/sections/mod.rs) use the existing
  preferences store for saved choices. The dialog owns search, selection, shortcut capture
  and confirmation. It passes profile, sign-out and update requests back to the application.
- [WindowState](crates/shared/window/src/state.rs) keeps the editor layout separate from onboarding.
  When returning from the editor on Wayland, the [launcher](apps/chawpick-ide/src/main.rs) opens
  a fresh window in the same process so the compositor can place it as it does at startup.
  The application keeps its account state, preference writers and background services. Other
  backends center the existing window and restore its position where supported.
- [Account](crates/account/src/session.rs) owns credentials and session renewal. Each saved login
  has a random local ID that survives token rotation. A [per-origin record](crates/account/src/session/local.rs)
  in the OS state directory contains only this ID and the active or signed-out state. Existing
  credentials without an ID remain readable on upgrade. The renewal worker checks this record
  every two seconds while idle so other windows can end their session offline, without waking egui.
  [Sign-out](crates/account/src/session/sign_out.rs) confirms local invalidation independently of
  the web request. Restoration retries pending keychain cleanup only for the closed login.
- [Local profiles](crates/preferences/src/profiles.rs) separate the signed-out onboarding draft
  and device choices in `device.json` from `profiles/<key>/preferences.json` under the
  [OS configuration directory](crates/preferences/src/location.rs). The key is a SHA-256 digest of
  the length-prefixed web origin and the authenticated user ID. The key names a directory and
  provides no encryption. Only the active file-backed profile exposes its sibling `notes/` path.
  A fresh account starts with the language, voice and theme chosen during onboarding. Edits after
  sign-in never update this draft. Motion, playback, Radar and startup layout stay on the device.
  Pending voice installation belongs to the local account. Credentials stay in `app-account`.
- [Profile loading](crates/ui/src/profile.rs) runs off the UI thread after sign-in or session
  restoration. Sign-out drops the receiver, restores the draft and detaches pending writes with
  their original destination. [Profile creation](crates/preferences/src/file/profile.rs) uses
  the onboarding draft and built-in defaults, ignoring the old shared `settings.json`. Concurrent
  first logins for the same account open the first complete file without overwriting it.
  Storage failures offer retry, temporary use or sign-out.
- An explicit sign-in always passes through the [workspace checklist](crates/ui/src/onboarding/screens/waiting/mod.rs).
  The active profile starts controls and note downloads independently of voice installation.
  The same workers continue in the editor. Each row reflects its own result. A fast response
  can paint completed rows immediately. Reduced motion uses static indicators and event-driven
  redraws. A failure offers targeted retry or entry with local data. Unresolved controls
  remain available for review from the bell. Restoring a session skips the checklist and
  resumes pending voice work and synchronization in the background.
- The [preference writer](crates/preferences/src/file.rs) locks each destination and
  [merges](crates/preferences/src/file/merge.rs) edits against the latest on-disk values before
  replacing the file atomically. A shortcut transfer includes both bindings. Concurrent assignments
  of the same key leave the last writer as its owner. Open windows refresh their snapshots on
  profile load. A conflicting edit to a missing wheel fails instead of targeting a different wheel.
- [Typography](crates/preferences/src/typography.rs) stores interface and code choices independently.
  The [font catalog](crates/shared/design/src/theme/fonts.rs) uses the preference value types
  and embedded [font files](assets/fonts/). `App` installs faces when entering the IDE and
  when the selected family or weight changes. Settings previews named faces without changing
  the active fonts. `App` registers a single system font provider with egui. When Settings
  opens, a background thread looks up the [Chinese language label](crates/ui/src/ide/title_bar/left/tools/settings/src/sections/general/language/mod.rs)
  in that provider. The egui context tracks the result across dialog openings.
- [Controls](crates/preferences/src/controls.rs) validates mode, panel, wheel and start menu
  shortcuts together. Older profiles receive the defaults for CODE (Alt+1), ZEN (Alt+2)
  and Mini Apps (Ctrl+Alt+Backquote) when those keys are free. Settings and the IDE use
  the physical Backquote key left of 1 across layouts. The start menu toggle can close Radar,
  Settings or the quick menu. Shortcut recording takes priority over the launcher.
  The stored primary modifier (`ctrl`) maps to Ctrl on Linux and Windows and Cmd on macOS.
  [Shortcut rules](crates/preferences/src/controls/shortcut.rs) separate storage validity from
  activation. Reserved bindings in older profiles survive edits but remain inactive. Settings
  flags them in the affected row and explains rejected key presses during capture.
- The [controls format](crates/preferences/src/file/shortcuts.rs) reads legacy arrays and writes
  version 2 on a controls edit. Missing bindings inherit Rust defaults and null clears a binding.
  The IDE owns the action IDs, default keys and conflict checks. A stored choice remains explicit
  if a later release adopts it as the default. When a saved shortcut occupies another action's
  new default, the inherited action waits until the key is free. This never writes a null.
  Retired or unknown global IDs round-trip without taking a key. Never reuse an ID for a different
  command. Only an explicit reset returns a stored choice to inheritance.
  The Mini Apps key remains `controls.start_menu`. Ordered wheels own their shortcuts and eight
  slots. Window merges use persistent IDs, including across rename and reorder.
- The IDE allows Default and two custom wheels. Profiles with up to thirteen existing wheels
  remain editable. The Default wheel stores its eight resolved `slots` for older readers.
  When `default_slots` matches those slots the installed IDE supplies the layout. A different
  array means an older editor changed the slots. A null baseline keeps the entire layout
  customized until Reset. Profiles without a baseline inherit only the original shipped layout.
  Reset leaves the activation key and all other wheels alone. Unknown command IDs remain
  inactive and in place until explicitly cleared, replaced or removed. Unrecognized structured
  data stays protected from destructive edits.
- [Control sync](crates/ui/src/control_sync.rs) belongs to App. It checks the active profile on
  entry and reconnection, and sends one snapshot after five quiet seconds or when Settings closes.
  The [session client](crates/account/src/session/controls.rs) uses the current desktop access token
  for each GET or conditional PUT to `/api/v1/settings/ide/controls`. Renewal and sign-out
  remain independent of the network request. Signing out drops the receiver and cancels local
  application of the result. Corrections to the open editor wait until Settings and the held
  wheel have closed.
- [Profile synchronization](crates/preferences/src/file/control_sync.rs) compares the current
  controls JSON with the last acknowledged SHA-256 digest in `controls_sync`. The digest and
  server revision live alongside controls in the same atomic preferences file. An existing
  controls object without metadata counts as a pending first upload. A fresh profile reads
  the server first. A late acknowledgement records the submitted digest, leaving any newer edit
  pending. Downloads validate the entire snapshot and recheck the file under the writer lock.
  When space permits, the file also stores the acknowledged JSON. On HTTP 409 the client
  fetches the current remote version. [Reconciliation](crates/preferences/src/file/control_sync/reconcile.rs)
  checks the baseline digest and merges independent bindings, wheel IDs and slots. Conflicting
  assignments and missing baselines require [review](crates/ui/src/control_sync/review.rs) from
  the notification center. The writer checks the local snapshot again before applying a choice.
  Any differences from the fetched version still require a conditional upload. Network calls
  run outside the file lock. Temporary profiles and the onboarding draft never participate.
- The [agent card](crates/ui/src/ide/title_bar/left/tools/settings/src/sections/keybindings/agents/mod.rs) saves the
  selected agent and sharing preference through `app-preferences`. The view displays six
  fixed shortcut slots for every agent.
- The [wheel editor](crates/ui/src/ide/title_bar/left/tools/settings/src/sections/action_wheel/mod.rs) assigns
  slots without executing commands. Each category scrolls within the action list and reveals
  the selected action. The [workspace wheel](crates/features/action_wheel/src/lib.rs)
  opens while its shortcut is held (running the hovered action on release, or cancelling
  when the pointer stays unmoved or returns to the center) and returns selections to the
  IDE. Both share the equal-proportion [radial control](crates/shared/design/src/components/radial.rs).
  `app-preferences` stores category destinations alongside the original Settings action. The
  IDE routes a destination to the first group in that category. The sidebar, editor and
  workspace wheel share [category icons](crates/shared/design/src/components/settings_icon.rs).
  Project commands remain unavailable until the workspace has an execution context.
- The [notification center](crates/ui/src/ide/status_bar/notifications/mod.rs) keeps a fixed header and
  space for two compact [notice cards](crates/shared/design/src/components/notice.rs). Additional
  rows scroll vertically. Truncated text is available on hover and keyboard focus. The Esc button
  and Escape key hide the panel and preserve its notifications. The bell badge uses the selected
  accent and counts items until they are dismissed or resolved. [SystemConnectivity](crates/shared/window/src/connectivity.rs) monitors OS signals
  off the UI thread so confirmed general disconnections stay separate from individual service retries
  and local write failures. Temporary floating confirmations coordinate with [Updates](crates/ui/src/ide/title_bar/right/update/mod.rs)
  and postpone while the notification center is open. Settings and the editor keep their local-write retries.
- A signed-in user can continue after a voice failure. This clears the blocking profile flag.
  [Voice recovery](crates/ui/src/voice.rs) belongs to the active IDE and survives closing Settings.
  Transient failures have bounded retries. Sign-out drops the job. Settings can request a missing
  selected voice again after restart.
- Settings and the quick menu request installed voices through the same asynchronous
  [voice list](crates/voice/src/list.rs). The requesting view owns the receiver.
  Settings starts audio only on an explicit preview or language change with effects enabled.
- The title bar owns the update popup. `App` keeps the client alive when the popup
  closes. The update engine owns package verification and installation.
- The quick menu sends accent and voice selections through `Ide` to `App`.
  `App` maps the saved accent to the design theme. The voice submenu queries
  `app-voice` off the UI thread and drops its receiver on close. The About window
  stays open independently of the menu through [app-window](crates/shared/window/src/dialog.rs).

See [AGENTS.md](AGENTS.md) for change rules and [shared code](crates/shared/README.md)
for when to promote a component.
