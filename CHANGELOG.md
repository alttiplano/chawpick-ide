# Changelog

[Chawpick IDE](https://chawpick.com/ide) is just getting started, and you're invited to watch it take shape. Follow every new feature, improvement, and bug fix as each release brings us one step closer to the IDE we envision.
<br>

<!-- --- -->

---
## [0.0.3] - 2026-12-22

### Interactive title bar and window restoration

- **Title bar** — Hover over the Chawpick logo or name to open the Notch. Click to pin it, then click the logo again or anywhere outside the panel to close it.
- **Editor window** — Chawpick IDE remembers your editor size and maximized state separately from setup. On Wayland, it retries resizing if setup opens at the minimum window size.
- **Get Started** — The welcome screen features refreshed model icons and smoother animations for the icons and the Get Started button.
- **Linux AppImage** — If the IDE cannot safely replace your AppImage, it explains the problem and offers a browser download for the matching version.

---
## [0.0.2] - 2026-12-22

### Windows preview and Linux updates

- **Windows x64** — Install the per-user `.exe`, choose a folder and open Chawpick IDE from Start or an optional desktop shortcut. The installer is unsigned and Windows SmartScreen may show a warning.
- **Linux x64** — Choose a `.deb` or an AppImage. The AppImage registers its own dock icon independently of the Debian package.
- **Updates** — The IDE verifies signed update metadata and selects the matching installer. Linux v0.0.1 users keep their existing update path.

---
## [0.0.1] - 2026-12-19

### 🎉 First public preview for Linux

Chawpick IDE is available for Linux x64 as a `.deb` package or an AppImage.
This early preview focuses on setup, sign-in, and updates.

- **Personalize your workspace.** Choose English, Spanish, or Simplified Chinese. Use a light or dark theme, or follow your system settings.
- **Choose a voice.** Listen to samples during setup and select a voice for offline use.
- **Sign in through your browser.** Return to the desktop app to explore the three-panel workspace and status bar.
- **Get notified about updates.** Review what's new, then choose **Update and restart** or **Later**.

Before installing an update, Chawpick IDE verifies the Ed25519 signature on the update manifest and checks the downloaded package against its SHA-256 checksum.

---

<sub>Maintained by [Alttiplano](https://alttiplano.com).</sub>
