# Contributing to Chawpick IDE

Thanks for wanting to help. This guide is short on purpose: read all of it before opening your first PR.

## Quick links

- **Discord:** [discord.gg/Dx4YUqgrm9](https://discord.gg/Dx4YUqgrm9): questions, ideas and help
- **Issues:** [github.com/alttiplano/chawpick-ide/issues](https://github.com/alttiplano/chawpick-ide/issues/new): bugs and proposals
- **Architecture:** [ARCHITECTURE.md](ARCHITECTURE.md): how the code is organized
- **Code of Conduct:** [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)

## What do you want to do?

1. **Fix a bug or something small** → open a PR directly.
2. **Add a feature or change the interface** → open an issue or ask on Discord first, and wait for
   a go-ahead before writing code.
3. **A large refactor** → don't open a PR unless a maintainer asks for it.
4. **Ask a question** → Discord.
5. **Report a security issue** → follow [SECURITY.md](SECURITY.md). Never in a public issue.

Opening a PR doesn't guarantee it gets merged. Confirming the idea first gives you the best chance.

## What we accept most

- Bug fixes.
- Performance improvements, with before and after numbers.
- Fixes for a specific platform: Linux, Windows or macOS.
- Documentation and translations.
- Tests for code that doesn't have them yet.

## Getting started

Install Rust 1.96 or later with [rustup](https://rustup.rs). This project follows the stable channel with
rustfmt and Clippy. See [rust-toolchain.toml](rust-toolchain.toml).

If you don't have Rust installed yet, run this on Linux or macOS:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

On Windows, use the installer from [rustup.rs](https://rustup.rs). Skip this step if Rustup is
already installed.

1. [Fork](https://github.com/alttiplano/chawpick-ide/fork) the repository.
2. Clone your fork and create a branch for your change from `dev`:

```sh
git clone https://github.com/YOUR-USERNAME/chawpick-ide.git
cd chawpick-ide
git remote add upstream https://github.com/alttiplano/chawpick-ide.git
git fetch upstream
git checkout -b my-change upstream/dev
```

On Linux and Windows MSVC, builds that include `app-terminal` need
[Zig 0.17.x](https://ziglang.org/download/) to compile libghostty-vt. CI uses 0.17.1.
Put `zig` on `PATH` or set `ZIG` to the absolute path of the executable before running Cargo.
macOS uses the pinned prebuilt library. For offline builds, set `GHOSTTY_RELEASE_DIR` to
the directory containing the release archives listed in the pinned `ghostty-vt-sys`
crate's `GHOSTTY.lock`. Running the built IDE requires neither Zig nor a Ghostty installation.

To keep Zig private to one checkout, extract its archive into `.cargo/local/` and create
`.cargo/local/config.toml`. Git ignores this directory, and `cargo clean` preserves it.
For Linux x86_64 with Zig 0.17.1, use the following configuration. Adjust the executable
path for other platforms. Existing environment variables take precedence.

```toml
[env]
ZIG = { value = "local/zig-x86_64-linux-0.17.1/zig", relative = true }
# Uncomment only when the pinned archives are present in .cargo/local/releases/.
# GHOSTTY_RELEASE_DIR = { value = "local/releases", relative = true }
```

### Check a change without signing in

Run these from the workspace root. The UI tests use simulated input and audio. You can
work on the title bar and panels without a desktop session, a web server or a voice catalog.

```sh
cargo test --locked -p app-ui --lib -- ide::
cargo test --locked -p app-window -p app-design
```

See [the module map](ARCHITECTURE.md) and [shared controls](crates/shared/README.md).
Account and voice tests in the full suite need local loopback sockets. They use test data.

### Run

On Linux, you can optionally install the local dock entry or refresh it after a name
or icon change:

```sh
scripts/linux/install-desktop.sh
```

Start the app (the first run takes a few minutes ⏱️):

```sh
cargo run --locked
```

The desktop app uses your OS profile and keychain. Linux x86_64 GNU builds include the
voice catalog. On Windows, macOS and Linux ARM64, ask the maintainer for the reviewed
catalogs before testing voice installation. Set `CHAWPICK_VOICE_CATALOGS` **before building**
to the directory containing the platform folders, for example `windows-x86_64-msvc/catalog.json`.
Without the catalog you can build and run tests, but onboarding may stop at voice setup.

## Before you open a PR

These three commands must pass:

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

- **One topic per PR.** If you touch several things, split them: a small PR gets reviewed and merged
  sooner.
- **At most 2 open PRs at a time.** Finish one before starting another.
- **Open the PR against `dev`**, never against `main`.
- **Title:** `type: summary`, for example `fix: left panel loses its width`. Types: `feat`, `fix`,
  `perf`, `docs`, `refactor`, `test` and `chore`.
- **Short description:** what changes, why, and how you tested it.
- **Visual changes:** add before and after screenshots.

We merge with *squash*: your PR lands in `dev` as a single commit.

## Performance

> *The best contribution may be what we manage to remove, simplify, or optimize.*

**Keep Chawpick fast and lightweight.** Before adding a feature, ask whether you can solve the
same problem by removing an unnecessary step, simplifying an existing control or making an
operation faster. Every new button, sound or animation should help users enough to justify
the extra complexity and resource use.

If your change can affect startup, typing, scrolling or memory,
measure before and after with `cargo run --release` and put the numbers in the PR.

- **Never block the window.** Slow work (network, disk) goes on a separate thread.
- **Every new dependency needs a reason.** Fewer dependencies mean faster builds and a lighter app.

## Project rules

The full rules are in [AGENTS.md](AGENTS.md) and [ARCHITECTURE.md](ARCHITECTURE.md). The most
important ones:

- **Keep egui in the presentation layer.** See the [architecture boundaries](AGENTS.md#architecture-boundaries)
  for the allowed locations.
- **Don't change the name, the icon or the version** (`crates/brand`, `assets/app-icon/`,
  `Cargo.toml`). The maintainer does that.

## AI tools

You can use AI to write code, but you are the author and you answer for every line:

- **Understand your code.** If you can't explain a change, don't send it.
- **Write your PR and your replies yourself.** We want to talk with you, not with a model. If you
  translate with AI, include your original text too.
- **No bots or autonomous agents** opening PRs, issues or comments.
- **No AI signatures** in commits or PRs. Remove lines like these before you submit:

```
Co-Authored-By: Claude <noreply@anthropic.com>
🤖 Generated with Claude Code
```

PRs that don't follow these rules will be closed.

## License

By contributing, you agree that your work is published under the license of the crate you touch:
[GPL-3.0-or-later](LICENSE-GPL) by default, or [MIT license](LICENSE) in crates whose `Cargo.toml` says
`license = "MIT"`.

---

<sub>Maintained by [Alttiplano](https://alttiplano.com).</sub>
