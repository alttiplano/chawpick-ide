# Chawpick IDE architecture

Chawpick is a **modular monolith**. One desktop application ships from a Rust workspace.
Cargo crates separate responsibilities. Rust modules keep the pieces of each feature together.
The desktop UI uses egui through eframe 0.38.1.

## What exists today

| Entry point | Responsibility |
|---|---|
| [apps/chawpick-ide](apps/chawpick-ide/src/main.rs) | Configure the native window, start the app and provide the relaunch function |
| [app-brand](crates/brand/src/lib.rs) | Product identity, version, repository, web and asset origins |
| [app-i18n](crates/i18n/src/lib.rs) | The languages, the computer's language and every message in English, Spanish and Chinese |
| [app-account](crates/account/src/lib.rs) | Browser sign-in, callback, token exchange, keychain, renewal and sign-out |
| [app-audio](crates/audio/src/lib.rs) | Play the onboarding music, sound effects and voice previews on the default output device |
| [app-settings](crates/settings/src/lib.rs) | Local preferences and onboarding progress in a small JSON file |
| [app-voice](crates/voice/src/lib.rs) | Stable voice IDs, bundled previews and verified offline voice installation |
| [app-update](crates/update/src/lib.rs) | Signed release discovery, package verification, native installation and startup confirmation |
| [app-ui](crates/ui/src/lib.rs) | Application state, onboarding, browser sign-in, editor panels, status bar and update dialog |

The binary depends on UI, update and brand. UI depends on account, audio, settings, update,
voice, i18n and brand. Account and update depend on brand. Settings and voice depend on i18n. Voice also uses brand for the app ID and public asset origin.
The desktop [package module](apps/chawpick-ide/src/package.rs) interprets the build marker
for the current OS, supplies the `--version` label and selects the update format for supported CPUs.
The update crate verifies the installation before checking for releases.
[Cargo.toml](Cargo.toml) owns dependency versions, profiles and workspace lints.
[Assets](assets/) ship with the app. [Packaging](packaging/) is per platform.
[Scripts](scripts/) keep shared checks and metadata at the top level.
Platform tools live in `linux/`, `windows/` and `macos/`. The `assets/` directory
holds icon and logo generators, and `release/` holds release tooling.
Run Python modules from the workspace root, for example
`python3 -B -m scripts.tests.test_ci`. Run all Python tests with
`python3 -B -m unittest discover -s scripts/tests`.
[Installer integration tests](scripts/tests/integration/) run separately in CI.

## Dependency direction

Each internal dependency must point to a **strictly lower** layer. Skipping layers is fine.
The last column describes future responsibilities. Add a crate only with its first real consumer.

| Layer | Current | Planned boundary |
|---|---|---|
| L4 · Application | apps/chawpick-ide | Compose dependencies, initialize the window and hand off control |
| L3 · Presentation | ui | Draw screens and translate input into actions. Own egui state and repaint requests |
| L2 · Coordination | — | onboarding combines account, settings and voice outcomes into navigation decisions |
| L1 · Features | account, settings, update, voice | settings owns preferences and validation. voice selects, installs and uses voice models |
| L0 · Foundations | audio, brand, i18n | storage resolves OS paths, downloads transfers files, i18n resolves messages |

- L0 crates have no internal dependencies. Pass the application ID to storage, destination paths
  to downloads and a locale to i18n. Keep brand dependency-free.
- Settings may use storage. Voice may use storage, downloads and audio. The coordinator passes
  the selected voice ID to voice. Features never reach into another feature's private state.
- Only L3 and the desktop entry point use egui. Lower layers expose typed data, actions, results
  and notifications. A click, a shortcut and a future CLI can invoke the same operation.
- Keep modules private by default. Expose a small API through the crate root. Prefer a module
  inside its owner until an independent responsibility justifies a new crate.

## UI ownership

The following is the target layout inside [crates/ui/src](crates/ui/src). Migrate existing
panels and dialogs only when working on them.

```text
lib.rs                         App lifetime and top-level view selection
onboarding/
  mod.rs                       Selection screens and their shared state
  controller.rs                Selection, browser handoff and preference updates
  flow.rs                      Current screen and the steps between screens
  layout.rs                    Split or full-width composition
  scene/                       Shared border, sound and visual state
    manta/                     Continuous contour animation
    logos.rs                   Get Started artwork and transitions
  screens/
    language/                  Language picker and its local pieces
    voice/                     Voice selection and sample controls
    appearance.rs              System, dark and light theme previews
    get_started/               Layout, headline and browser sign-in button
    waiting/                   Browser waiting scene and setup checklist
  widgets/
    audio_controls/            Ambient sound and motion controls
    navigation.rs              Back, Continue and the Enter key
ide/                           Main workspace after onboarding
  mod.rs                       Entry point for workspace UI
  title_bar/                   Workspace title bar content and wordmark
  status_bar/                  Bottom status and account actions
  sidebar/                     Navigation between workspace views
  explorer/                    Project files and folders
  editor/                      Code editing surface
  terminal/                    Terminal view and input
  chat/                        Agent conversations
settings/                      Future preferences dialog and sections
components/                    Controls reused across features
theme/                         Colors, typography, spacing and motion
```

Keep a piece beside its only caller. Move it to onboarding widgets when several steps use it,
then to components if another feature uses it. A small screen can start as a single Rust file.
A larger module's entry point composes its parts. The nearest common parent owns shared UI state.

The [controller](crates/ui/src/onboarding/controller.rs) represents selection and browser
waiting as mutually exclusive stages. The app keeps neither stage while using the editor.
A single [scene](crates/ui/src/onboarding/scene/mod.rs) follows the user through all five
screens. The first three change the left column. Get Started expands the same manta across
the window and the browser handoff freezes it. When the window is too small for the water,
the animation toggle hides and the music toggle moves to the
title bar, left of the window buttons. On macOS the compact layout keeps a strip for it.

The [IDE module](crates/ui/src/ide/mod.rs) owns the [title bar](crates/ui/src/ide/title_bar/mod.rs)
in development and release builds. Hovering over the SVG wordmark opens the
[Notch](crates/ui/src/ide/title_bar/notch.rs). A click pins it until the next click
on the wordmark or outside the panel. Draw the wordmark inside the title
bar, then anchor the hover overlay to the bar's measured bottom edge. The overlay
reserves no editor space and yields to the update panel.
The [window controls](crates/ui/src/components/window_frame.rs) stay shared with
onboarding. For now, `App::show_main` composes the workspace and
[panels](crates/ui/src/panels) holds the existing panels and status bar.
Move each view under `ide/` as it changes. Add the other modules above with their
first working UI. Keep process management and agent execution in lower layers.

In debug builds the editor owns an [update preview](crates/ui/src/update/mod.rs)
that simulates the next patch version. Release builds get the target version from the live offer.
The [state machine](crates/ui/src/update/state.rs) takes timestamps and user actions.
The title bar and manual check share a single nonmodal panel. Hover opens it below the
title action. The button and panel share a hover region with a short grace period for
pointer travel. Keyboard and manual checks also work without hovering. Dismissing the panel preserves the
offer or active transfer. Signing out discards the preview. The preview uses no network,
installer or process control. Release builds omit the simulated controls.

[Windows installers](packaging/windows/README.md) mark the executable as `exe`.
[Mac bundles](packaging/macos/README.md) use `dmg` and the ID `com.chawpick.ide`.
On Mac the native title bar remains intact. The editor displays the wordmark and any
update action in a strip below it. Linux uses `deb` or `appimage` for desktop integration.
On all three systems the [live panel](crates/ui/src/update/live.rs) uses the
installed application's CPU (x64 or ARM64) and package format. New clients
and the DEB helper require an exact target in the signed schema 2 manifest
(`update-v2.json`).
Keep publishing `update.json` with its own signature and both Linux x64 packages for
the original v0.0.1 clients. Never fall back between schemas after an error.
A single app-scoped client polls after the first frame, independent of sign-in. The editor
owns the controls. Only an eligible build with a provisioned trust anchor can perform
network checks. Unmarked builds and builds without trusted keys explain their status on
manual checks. Public trust anchors are embedded at build time. The verifier accepts no
environment overrides, user-supplied key or custom endpoint.

The client uses a wall-clock deadline and requests one delayed repaint while idle.
After a missed deadline the next frame schedules one check. Each active operation owns
a cancellation flag and a channel. Workers wake egui on results and whole percentage
changes. Closing the panel keeps a transfer alive. Dropping the task stops further
progress and discards late results. Requests have bounded timeouts.

[Discovery](crates/update/src/transfer.rs) reads only the manifest and detached signature
from the branded GitHub repository. A mismatched pair or interrupted request gets one
complete retry. [Validation](crates/update/src/manifest.rs) checks Ed25519 with aws-lc-rs,
already used by rustls, before deserializing the exact schema. Only the selected signed
package can be fetched after consent. The client checks byte count and SHA-256 while
streaming.

For DEB, the [client](crates/update/src/deb/mod.rs) keeps the signed manifest,
signature and verified package in one anonymous file. The accepted update starts
the installed helper through pkexec with that file on standard input. The desktop
agent handles credentials. Only the [helper](crates/update/src/deb/helper.rs)
runs as root. It accepts no arguments, checks installed ownership and version,
authenticates the manifest with embedded keys, then hashes a private copy and
checks its Debian identity before invoking APT with external sources disabled.
Both processes inspect dpkg state. An uncertain transaction blocks retries
until the user checks the installation. Neither process relaunches the editor.

Packaged AppImages check the signed manifest even when the current file cannot be
replaced. For a newer matching release, the worker checks local installation conditions.
If automatic replacement is unavailable, the editor explains why and offers to open
the selected AppImage's versioned GitHub download in the browser. Installation checks
run again on acceptance. Failed manifest verification never offers a download.

On Linux the [AppImage installer](crates/update/src/appimage/mod.rs) requires a
matching read-only FUSE mount and a user-owned image and directory. It locks the
original and stages the full download beside it. The worker checks the staged bytes
again, preserves the executable mode and syncs the file before using Linux
`RENAME_EXCHANGE` relative to the open directory. The old image survives at the
staging name. Filesystems without atomic exchange support cannot self-update.

The [restart coordinator](crates/ui/src/update/live.rs) waits for settings writes,
voice installation and session renewal before permitting installation or restart.
**Update and restart** covers the download, installation and relaunch. The OS
can still require authorization. If work becomes unsafe, cancel the automatic
restart and wait for explicit action after the work finishes. Failed writes
keep restart disabled. A reservation prevents another session renewal. Only
the initiating window closes. Existing settings, voice storage and keychain
restoration handle the next session. Temporary sign-in requires another login.

The [native installer](crates/update/src/native/mod.rs) stages the raw EXE or
DMG privately, then locks per user and rechecks size and SHA-256. On Windows,
[Inno Setup](crates/update/src/native/windows.rs) installs a versioned executable
alongside the running one and updates the Start menu and optional desktop
shortcut. The Windows-only `windows-registry` crate reads Inno's per-user
`InstallLocation` without a shell or unsafe application code. The updater
checks the active version and executable path before installing in that
same folder. Interactive setup can launch the app on Finish. Silent setup
leaves the launch and confirmation to the updater. [Windows recovery](crates/update/src/native/windows/recovery.rs)
records the previous binary digest, Inno display fields and shortcut contents in memory.
A failed launch or early exit restores the previous active version after checking the
registered location, replacement version and previous binary. It preserves shortcuts
edited after Setup. A timeout leaves both versions in place. On macOS the
[installer](crates/update/src/native/macos.rs) mounts the DMG read-only, checks
the signature, bundle identity, version and CPU, and exchanges the copied app
atomically with the original. A failed launch can swap it back. An uncertain
launch preserves both copies. A version-specific receipt binds confirmation
to the installed executable digest. Only a usable frame can acknowledge it.
The original window stays open if confirmation fails or takes over 60 seconds.

The [Linux handoff](crates/update/src/restart.rs) serializes installations with
a per-user file lock. A private receipt under the XDG state directory identifies
the installed format, device, inode and target version. For AppImage it also
records the adjacent backup name, inode and digest. It contains no credentials
or executable command. The desktop launches the validated package as the same
user. The new process checks its own installation after a usable frame and
claims the matching receipt once, even after a deferred manual startup.
Acknowledgement uses the original open file descriptor. The old window waits
up to 60 seconds and stays open if confirmation is uncertain.

A failed AppImage launch can restore the previous file once while the original
process still holds both identities and the previous hash. Confirmation retires
only a matching backup. A failed DEB launch directs the user to the package
manager. Startup never triggers another relaunch.

[Flow](crates/ui/src/onboarding/flow.rs) owns the current screen. A screen only reports Back or
Continue, so transitions stay apart from drawing. Every screen has its own widget IDs and opens
without focus, so a held key never reaches the next one. A second Continue within 0.3 s belongs to
the same double-click. Back never waits. Continue on the language screen saves and applies the
language. Settings stores the current step on each transition. The flow resumes at the saved
step, falling back to language if it is missing or to voice if the saved voice no longer matches
the language. Older profiles without a step start at language.
The [voice carousel](crates/ui/src/onboarding/screens/voice/carousel/mod.rs) belongs to the voice screen and
its state to the onboarding, so each language keeps its voice when going back. Continue saves the
selected voice by its permanent ID, and the next launch starts from it, or from the first one if the
catalog no longer has it. The look of a voice follows its ID, apart from the catalog. The selected sphere has a mesh of its own. It follows how loud
its voice speaks, at 60 frames per second, and in silence it moves slowly, at 30. The others share a
second mesh, rebuilt only while they slide or when their size, theme, scale or hover changes. Pausing
the animation holds the slow movement but not the one of a voice. With reduced motion or in a hidden
window nothing moves. A still carousel requests no repaint, and the manta keeps its own timer.
The carousel only asks to play or stop a preview, and the onboarding passes that to the sound handle.
The selected voice speaks when the screen opens, and another one after resting 0.3 s in the center,
so voices passed by never decode. Space or a click on its sphere stops or repeats it, and leaving the
screen stops it. Back from appearance plays the same voice again.

The [appearance screen](crates/ui/src/onboarding/screens/appearance.rs) shows three static sea
previews. Choosing a theme updates the whole window and saves the preference immediately. System
tracks the desktop even after a manual override ends. The app applies the saved preference before
the first frame. Continue opens [Get Started](crates/ui/src/onboarding/screens/get_started/mod.rs)
in the same window. Back returns to appearance.

Get Started expands the same contour scene, with the version label hidden. The decorative
models and the Chawpick mark share a single 1024 × 1024 texture. Run
`python3 scripts/assets/model-logos.py` with PyGObject, librsvg and Pycairo to pack the
256 px PNGs from `assets/icons/ai-logos/glass` and the SVG mark. Only the generated sheet
is embedded.

Keep the same window across transitions. The first launch uses 1200 × 760 logical points
with a 640 × 400 minimum. eframe saves the window size and maximized state in the user's
application data directory, keyed by the desktop ID. It restores the position where the
window system supports it. While onboarding owns the window, [window state](crates/ui/src/window_state.rs)
keeps the editor size and maximization separately in that storage. Entering onboarding
after sign-out or expiry requests a normal window sized to fit the monitor. Returning
to the editor reapplies its saved state and resumes native persistence. egui widget
state stays in memory.
Respect resizing and display scaling. On Linux and Windows the system's
title bar is off and [window_frame](crates/ui/src/components/window_frame.rs) draws the app's own:
a drag area, minimize and close in onboarding (plus maximize or restore in the editor), and resize edges, handing moves and resizes back
to the system. macOS keeps its native title bar.

On Linux the window ID, launcher filename, StartupWMClass and icon name use
`chawpick-ide` for DEB, `chawpick-ide-appimage` for AppImage and `chawpick-ide-dev` for development.
The [portable launcher](apps/chawpick-ide/src/appimage.rs) registers under the user's XDG data
directory before opening the window. It refreshes the path on launch after a move. TryExec
hides the entry when the image is gone. Only an exact match for the old generated AppImage
entry can be retired. The development installer backs up its own matching legacy entry.
These desktop IDs do not change the shared product ID, account, voice storage or updater.

The onboarding scene owns the sound handle. One worker and one output device serve the
music, the effects and the voice previews. A saved pause skips device initialization until the
first effect or preview.
The worker decodes the embedded [melody.ogg](assets/audio/ambient/melody.ogg) with Symphonia
into a 250 ms stereo ring buffer (96 KB) once the music plays. The worker and the
device callback exchange samples through `rtrb` without locking. The worker decodes
[language.ogg](assets/audio/notifications/language.ogg) once into memory (34 KB). The
shared mixer consumes music samples, applies fades and mixes one effect voice. A new
language change restarts that voice after a 3 ms fade, so sounds never overlap. A
[preview](crates/audio/src/preview.rs) is decoded whole on the worker when asked for, at most 1 MB,
and freed there once it ends. The worker also measures its [loudness](crates/audio/src/loudness.rs)
60 times per second, whole and in two bands. The callback takes the preview without waiting, fades it
out over 8 ms when it stops and publishes the loudness of what it plays, which the interface reads
from memory. Only one plays at a time. While it speaks, the callback [lowers](crates/audio/src/duck.rs)
the music to a fifth of its level in 0.2 s. It waits 0.5 s after the voice, so going through voices
keeps the music low, and brings it back in 0.8 s.
Muting the music leaves effects and previews audible. With the music paused, the device stops 2 s
after the last of them and the worker parks. Leaving the scene disconnects the handle and releases
the device after a short fade. Output failures leave navigation usable, and a preview then just ends. The next
request to play, whatever it is, replaces a failed worker, at most once every 2 s, so sounds recover
without touching the music and quick requests never start a thread each.
[Device output](crates/audio/src/output.rs) uses CPAL with WASAPI on Windows and miniaudio
on Linux and macOS. Both receive the same 48 kHz stereo float samples. Linux loads its
audio backend at runtime. Only the ARM64 miniaudio builds need libclang for bindgen.

## Session and onboarding

The [account view](crates/ui/src/account.rs) restores the session before creating onboarding.
A restored session opens the editor directly unless a voice installation is pending. The editor shows a warning if the session could
only be kept in memory. Get Started launches one browser attempt per activation and hands its
scene to [Waiting](crates/ui/src/onboarding/screens/waiting/mod.rs). Waiting freezes the water and
fades the music over 1.5 seconds without changing the saved mute. Account handles Escape to
cancel and the platform copy shortcut for the sign-in link. A failure allows retry or cancellation.
Waiting keeps the scene, navigation context, language picker and per-language voice indices.
It releases the carousel's particle meshes and textures. Cancel returns the scene to Get Started
and restores the voice choices. The carousel builds its graphics on demand if revisited.
Sign-out and expiry resume the saved step.

Language, voice ID, theme, music and motion preferences stay on the device. A fresh profile
chooses them before sign-in. The [voice catalog](crates/voice/src/catalog.rs) fixes the order of
four voices per language. Keep all twelve [recordings](assets/audio/README.md) available offline
and preserve their IDs when changing names or artwork. The recordings contain no synthesis engine.

Get Started records `voice_pending` and starts browser sign-in. During Waiting,
[preparation](crates/ui/src/onboarding/preparation.rs) starts a single installation of the
selected voice in parallel. Only a valid session and a verified installation allow first
entry. A failed transfer keeps the session and offers a localized retry. A browser failure
cancels ongoing work and leaves verified data available. Each attempt uses its own channel
as its identity, so superseded workers cannot supply a result to a later attempt.

The waiting screen shows browser instructions until authentication succeeds, revealing a delayed
Open browser action to reopen the active sign-in URL without restarting the callback listener
or interrupting voice installation. Once signed in, it reports
compressed byte progress across missing files. A resumed file includes its accepted offset.
Progress stays below 100% until verification and publication succeed. The editor consumes the
completed stage once and clears the pending flag. A restored session with this flag reuses
Waiting without reopening the browser. Existing profiles without the flag skip model checks.
There is no timeout bypass. Unsupported platforms cannot complete a new voice installation.

[VoiceInstall](crates/voice/src/install/mod.rs) starts a worker on explicit request, returns a
single typed result through polling and wakes its caller on percentage changes and completion. Dropping the handle
requests cancellation. A blocked read can take until its timeout. A dedicated HTTP client
uses the brand asset origin without session credentials or redirects. The embedded catalog
pins exact manifest sizes and SHA-256 values. Each manifest authenticates both downloaded
and decoded files. The worker checks the platform, runtime family, versions, executable
paths and audio format, then streams Zstandard decompression with output bounds.

[The build script](crates/voice/build.rs) selects one catalog using Cargo's target triple.
Linux x86_64 GNU keeps the [published catalog](crates/voice/src/install/catalog.json).
For Linux ARM64 GNU, Windows MSVC x64 and ARM64, and macOS Intel and Apple Silicon,
set `CHAWPICK_VOICE_CATALOGS` at build time to the absolute directory containing
`<platform>/catalog.json`. The script checks the selected file against its reviewed
SHA-256 before embedding it. Keep these inputs outside the repository. Update the
digest after reviewing each new catalog. A developer build without the required input
retains bundled previews and returns `UnsupportedPlatform` before any download.
Release jobs must provide the corresponding catalog and test installation for each target.

The per-user store lives under `chawpick-ide/voices` relative to the following roots.

| OS | Root |
| --- | --- |
| Linux | Absolute `$XDG_DATA_HOME` or `~/.local/share` |
| Windows | `%LOCALAPPDATA%` |
| macOS | `~/Library/Application Support` |

An OS file lock coordinates installers. The store keeps resumable transfers under
`tmp/`, verified content in `blobs/<sha256>` and complete trees in
`installed/<platform>/<id>/<version>/`. Linux x86_64 GNU continues using
`installed/<id>/<version>/` so existing installations work offline. Hard links share
compatible data. A same-volume rename publishes the tree and manifest together.
Earlier versions survive a failed update. Settings owns the selected ID. Changing project
or signing out leaves the installed files in place.

- Account owns authentication and credentials. A successful exchange and a restored session
  are separate events. It knows nothing about language screens or model downloads.
- Settings owns local choices and resumable progress. Persist stable IDs and a format version.
  Keep transient animation state, browser attempts and credentials out of preferences.
  [Settings](crates/settings/src/lib.rs) reads `settings.json` once at startup and replaces it
  off the UI thread after each change. It lives in `$XDG_CONFIG_HOME` or `~/.config` on Linux,
  `~/Library/Application Support` on macOS and `%LOCALAPPDATA%` on Windows, under the app ID.
- UI displays the current state. When an action starts work, dispatch it once, outside the
  per-frame drawing path. Workers notify the UI when their results are ready.

### Desktop account contract

[SignIn](crates/account/src/sign_in.rs) creates a fresh PKCE S256 attempt and listens on
`127.0.0.1:0`. Only debug builds honor `APP_WEB_URL`. Production uses the brand origin.

1. Open `GET /api/v1/auth/authorize?port=…&state=…&challenge=…`. Preserve the authorization
   destination through web sign-in and username creation as one encoded `next` value.
   [PKCE](crates/account/src/pkce.rs) uses 32 random bytes for the verifier and 16 for state,
   encoded as unpadded base64url. Only the challenge and state travel through the browser.
2. [Callback](crates/account/src/callback.rs) accepts `GET /callback?code=…&state=…` with the
   expected state. Unrelated routes return 404. Invalid input returns 400 and leaves the attempt
   pending. Stop listening on success, cancellation or the ten-minute deadline.
3. [API](crates/account/src/api.rs) posts JSON to `/api/v1/auth/token` with grant type
   `authorization_code`, `code` and `code_verifier`. The code is single-use and expires 60 seconds
   after issuance. The server checks and consumes it atomically and creates a separate session
   from the verified identity without sharing browser cookies. On success the browser goes to
   `/@<username>?from=ide`. The profile notice has no role in desktop authentication.
4. Both grants return `access_token`, `refresh_token`, Unix `expires_at` and `user` with stable
   `id` and mutable `username`. Renew at the same endpoint with grant type `refresh_token` and
   the refresh token, without a bearer header.
5. [Session](crates/account/src/session.rs) owns authenticated requests. Sign-out calls
   `POST /api/v1/auth/logout` with a bearer token and clears the matching local account even
   offline. The browser session is independent. On 401, renew and retry at most once.

[Store](crates/account/src/store.rs) persists only the account ID, username and refresh token
in the OS keychain, keyed by service and web origin. Without a keychain, keep the session in
memory and inform the user. A saved session opens offline while renewal retries. Re-read the
keychain before renewal and before saving over the source token. On rejection clear only the
matching token. These checks reduce races across processes but do not make keychain writes atomic.

The session worker renews immediately on restore and then a minute before expiry, with at least
30 seconds between scheduled renewals. It checks wall time at least every five minutes while
awake. Network outages trigger retries starting at 10 seconds and doubling up to five minutes.
Another window may only detect sign-out on renewal, about 59 minutes for a one-hour token.
Exiting during token rotation can leave an older token in the keychain and require sign-in again.

### Onboarding release checks

Run the workspace checks in [AGENTS.md](AGENTS.md). Keep simulated authentication and
transfer tests separate from native checks on Linux, macOS and Windows.

- Start with a fresh profile and restart at each step. Check all three languages, all
  theme choices, keyboard and pointer input, resizing, high zoom and reduced motion.
- Play previews offline with music muted and unmuted. Check rapid changes, unplugging
  the output device, and leaving the screen during playback.
- Use a test account to check browser return, cancellation, retry, timeout, keychain
  failure, offline restore, reconnection, revocation and independent browser sign-out.
  Run two windows across a token renewal and switch accounts without overwriting a newer session.

## Startup and resources

Show the first usable view without waiting for the network. Resolve essential local preferences
early to avoid a theme or language flash. Restore the session in the background. Hold a neutral
frame while routing is undecided. Keep online work, file scans and audio decoding off the UI thread.

eframe follows the system's light or dark mode on macOS and Windows. On Linux winit reports none,
so the [theme](crates/ui/src/theme/portal.rs) asks the XDG desktop portal over D-Bus. The first
frame waits up to 100 ms for the answer, and later changes apply while the app runs.

Load optional engines on demand. Render static screens on events and animate visible scenes only.
Compare release builds on the same machine. Record cold and warm time to first frame and first
interaction, idle memory, idle CPU/GPU, animated load and artifact size before setting budgets.

Bundle small previews, ambience and artwork. Keep installed assets in per-user local application
data, scoped by app ID and reusable across projects. Separate disposable transfers, preferences
and credentials. Use stable identifiers across locales and keep account-specific work isolated.

Messages are compiled into [i18n](crates/i18n/src/lib.rs), so every language works offline.
The UI translates typed errors from lower layers. Chinese text uses the system's CJK font through
eframe's font fallback, which picks Simplified Chinese glyphs when the system locale is Chinese.

## Future direction

**Zen is a planning space.** Discuss goals, inspect context, compare approaches and prepare a plan.
Execution starts only after explicit approval. Keep the planning conversation independent of
the mechanism that eventually runs a command.

A future CLI and keyboard shortcuts should use the same application actions as the UI. Consider
a native terminal with the user's shell (including Fish), evaluate `alacritty_terminal`, and
explore provider and CLI session management informed by F1. Editor tooling, workspaces, extensions,
Git, translation and spellchecking remain future consumers. None is a startup dependency.
