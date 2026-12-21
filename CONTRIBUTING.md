# Contributing to Piko Wallpaper

Thanks for your interest. The project is in early development, so the most useful
contributions right now are bug reports from real machines (especially different Windows
builds, GPUs and monitor setups), focused pull requests, and feedback on the
[wallpaper format](spec/wallpaper-format.md).

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Development setup

You need:

- Windows 10 or 11 (other systems are not supported yet).
- [rustup](https://rustup.rs). The toolchain is pinned in `rust-toolchain.toml` (stable, with
  rustfmt and clippy) and installs itself on the first `cargo` command.
- The MSVC build tools (Visual Studio Build Tools, "Desktop development with C++").
- For the desktop UI only: Node.js (current LTS), [pnpm](https://pnpm.io) and the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/).

Common commands, from the repository root:

```sh
cargo build                                          # everything
cargo test --workspace                               # all tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run -p piko-daemon                             # run the engine
cargo run -p piko-cli -- status                      # run the CLI against it
```

The desktop UI is a separate pnpm project with its own Cargo project in `src-tauri`:

```sh
cd apps/desktop
pnpm install
pnpm tauri dev     # UI with hot reload
pnpm check         # svelte-check / TypeScript
pnpm build         # frontend production build
```

`src-tauri` is a Cargo workspace of its own, so the commands above do not reach it. CI runs
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` there too.
It needs the frontend build and the engine binaries: run `pnpm build` and
`node scripts/prepare-sidecars.mjs --debug` first.

Useful while developing:

- `cargo run -p piko-cli --example cli_mock_daemon` starts an in-memory stand-in daemon, so
  you can work on clients without a desktop window.
- `PIKO_DAEMON_PATH=<exe>` tells `piko start` which daemon binary to launch.
- `PIKO_DATA_DIR=<dir>` moves the library, settings and logs, and `PIKO_SOCKET_NAME=<name>`
  moves the IPC socket. Set both to run a development engine next to an installed one
  without touching its data. An engine with its own socket name also leaves the autostart
  entry alone.
- `cargo run -p piko-render --example render_previews -- examples/wallpapers sheet.png`
  renders every bundled shader into one contact sheet: the quickest way to check a new one.
- `cargo run -p piko-clock --example render_clock -- clock.png` renders a range of clock
  styles into one image.
- `cargo run --example online_probe -- motionbgs rain` (from `apps/desktop/src-tauri`) runs a
  live search against one Discover source, to check that it still answers the way the code
  expects.

## Crate map

| Crate | Responsibility |
|---|---|
| `piko-core` | Manifest, configuration, wallpaper library. No platform code. |
| `piko-ipc` | Protocol types, blocking client and server transport. |
| `piko-platform` | Desktop integration: monitors, wallpaper windows behind the icons, still pictures (images, the clock) handed to the compositor. |
| `piko-render` | wgpu rendering of shader wallpapers; image wallpapers are laid out on the CPU. |
| `piko-video` | Video playback through the OS decoder. |
| `piko-clock` | The clock drawn over the wallpaper (Direct2D and DirectWrite). |
| `piko-web` | Web wallpapers in a sandboxed WebView2, served from their folder over `piko://`. |
| `piko-audio` | The spectrum of the sound output, for wallpapers that react to music. |
| `piko-rules` | Pure playback-rule logic (run, throttle, pause). Fully unit-testable. |
| `piko-daemon` | The engine binary that ties everything together. |
| `piko-cli` | The `piko` command-line client. |
| `apps/desktop` | Tauri 2 + Svelte 5 UI, a client of the daemon like the CLI. |

Keep dependencies pointing downwards: `piko-core` depends on nothing internal, clients depend
on `piko-ipc`, and only the daemon depends on the crates that draw, play or listen.

## Coding standards

- **Formatting:** `cargo fmt --all` (configuration in `rustfmt.toml`). CI rejects unformatted
  code. Frontend code follows the existing style (2-space indent, see `.editorconfig`).
- **Lints:** `cargo clippy --workspace --all-targets -- -D warnings` must pass. Do not silence
  a lint without a comment explaining why.
- **Tests:** new logic comes with unit tests. Parsing, rules and anything else that does not
  need a GPU or a desktop must be testable without one.
- **Errors:** `thiserror` for library error types, `anyhow` in binaries. No `unwrap()` on
  anything that can fail at runtime outside tests.
- **`unsafe`:** only where an OS or GPU API requires it, as small as possible, with a
  `// SAFETY:` comment.
- **Performance:** the daemon runs all the time. Changes must not add work while the
  wallpaper is idle or hidden. Say so in the pull request if a change affects idle CPU, GPU or
  memory use.
- **Dependencies:** prefer the workspace versions in the root `Cargo.toml`. New dependencies
  must have a GPL-3.0-compatible licence (checked by `cargo deny check`).

## Commits and pull requests

- Write the commit title as a short imperative sentence that says what changes for whoever
  reads the history: "Keep an unreadable config instead of overwriting it". No prefix or
  scope. Put the reason in the body when the title does not make it obvious.
- One change per commit, and every commit builds.
- Add a line to "Unreleased" in [CHANGELOG.md](CHANGELOG.md) for anything a user would notice.
- Keep pull requests focused on one change. Describe what changed, why, and how you tested it
  (Windows build, GPU and monitor setup when relevant).
- Make sure fmt, clippy and tests pass locally; CI runs the same checks.

There is no CLA and no DCO sign-off. You keep the copyright of your contributions and license
them under the licence of the files you change: GPL-3.0-or-later for the application, and
MIT OR Apache-2.0 for `spec/` and `examples/`.

## Changing the wallpaper format or the IPC protocol

The manifest format (`spec/`, `piko-core::manifest`) and the IPC protocol (`piko-ipc`) are
contracts with wallpaper authors and third-party clients, so they change through a short RFC:

1. Open an issue titled `RFC: <summary>` describing the motivation, the proposed change
   (exact fields or messages), compatibility with existing wallpapers and clients, and the
   alternatives you considered.
2. Wait for maintainer feedback before writing the implementation.
3. The pull request updates the spec document, the Rust types and their tests together.
   Incompatible protocol changes bump `PROTOCOL_VERSION`; format changes follow the
   versioning rules in the spec.

Significant architectural decisions are recorded as ADRs in `docs/adr/`.

## Reporting bugs

Use the issue forms on GitHub. For wallpapers that do not display correctly, use the
"Wallpaper compatibility" form. Security problems go through a private advisory, see
[SECURITY.md](SECURITY.md).
