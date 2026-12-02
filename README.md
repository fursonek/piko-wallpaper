# Piko Wallpaper

A free, open-source live wallpaper engine for Windows. It shows shaders, videos and images on
your desktop, behind the icons, and gets out of the way when you are busy.

![The library: your displays on top, wallpapers below](docs/images/library.png)

> **Status: 0.1, first public version.** For Windows 10 and 11; so far it has only been run
> on Windows 11 (25H2). It is young: expect rough edges, and expect the wallpaper format and
> the IPC protocol to change before 1.0.

## What it does

- **Shader, video and image wallpapers**, a different one per display if you like.
- **18 wallpapers included**, all rendered live on the GPU.
- **Pauses by itself** when a fullscreen app or a maximized window covers a display, on
  battery, when the session is locked or remote, or while apps you list are running.
- **A small app to manage it**: drag a wallpaper onto a display, import files by dropping
  them on the window, choose how images fit, set frame-rate limits. English and Polish.
- **A command line** (`piko`) that can do everything the app can.
- **An open format**: a wallpaper is a folder with a `wallpaper.toml`, documented in
  [`spec/wallpaper-format.md`](spec/wallpaper-format.md).

![Details of a wallpaper](docs/images/details.png)

## Why another wallpaper engine

- **Light.** The engine is a small background process written in Rust. The app window is a
  separate process that exists only while it is open. A wallpaper nobody can see does no
  GPU work.
- **Free and open.** No store account, no payment. GPL-3.0-or-later.
- **Safe by design.** Wallpaper packages never run native code.
- **Scriptable.** The app and the CLI are equal clients of one local protocol.
- **Cross-platform goal.** Windows first; Linux (Wayland and X11) and macOS are planned.

### Measured, not promised

Numbers from one development machine (Windows 11, three displays, Radeon RX 7900 XTX),
release build. They are a snapshot, not a benchmark: there is no comparison against other
engines yet.

| State | CPU (share of one core) | Memory (working set) |
|---|---|---|
| Running, no wallpaper shown | 0% | about 15 MB |
| Wallpapers paused | 0% | unchanged |
| One 1080p60 video | about 2 to 4% | about 105 MB |
| Shader wallpapers at 60 fps | about 2.5% per display | about 115 to 135 MB |

Most of the memory is the graphics device and the GPU driver, which the engine opens only
while a wallpaper is showing. In a 12-minute run with three shader wallpapers, memory and
handle counts stayed flat.

## Install

Download `Piko Wallpaper_x.y.z_x64-setup.exe` from the
[Releases](https://github.com/fursonek/piko-wallpaper/releases) page and run it. It installs
for the current user only and needs no administrator rights.

The installer is not code-signed yet, so Windows SmartScreen will warn about an unknown
publisher: choose "More info", then "Run anyway". Signing is planned; see
[`docs/RELEASING.md`](docs/RELEASING.md).

To remove it, use "Installed apps" in Windows Settings. Your library and settings stay in
`%APPDATA%\piko\PikoWallpaper`; delete that folder to remove them too.

## Using it

Open **Piko Wallpaper** from the Start menu. The top of the window shows your displays; below
is the library.

- **Show a wallpaper:** drag it onto a display, or select it and press "Set wallpaper".
  Double-clicking sets it on the selected display (or on all of them).
- **Add your own:** drop image, video or `.wgsl` shader files on the window.
- **Pause everything:** the button at the bottom of the sidebar, or the tray icon.

Closing the window does not stop the wallpapers: the engine keeps running in the background,
with an icon in the notification area. Quit it from that icon.

### Command line

`piko` talks to the running engine.

```sh
piko start                          # start the engine in the background
piko set ~/Videos/waves.mp4         # import a file and show it on every display
piko set piko.outrun -m DISPLAY2    # show an installed wallpaper on one display
piko fit contain -m DISPLAY2        # cover | contain | stretch | center
piko status                         # engine state and displays (ids come from here)
piko list                           # installed wallpapers
piko pause | resume | toggle
piko import a.png shaders/neon      # files or wallpaper folders
piko remove local.waves
piko config path | show
piko quit                           # stop the engine
```

Add `--json` to any command to get the engine's raw responses as JSON, one object per line.
Exit codes: `0` success, `1` error, `2` invalid usage, `3` engine not running.

### Writing a shader wallpaper

A shader wallpaper is one WGSL file that defines `piko_main`:

```wgsl
fn piko_main(frag_coord: vec2f) -> vec4f {
    let uv = frag_coord / piko.resolution;
    return vec4f(uv, 0.5 + 0.5 * sin(piko.time), 1.0);
}
```

Drop the file on the app window, or run `piko set my-shader.wgsl`. The engine provides
`piko.resolution`, `piko.time`, `piko.delta`, `piko.frame` and `piko.mouse`; the full
contract is in the [format specification](spec/wallpaper-format.md). The bundled wallpapers
in [`examples/wallpapers`](examples/wallpapers) are a good place to start from.

## Roadmap

**Done in 0.1**
- [x] Engine with tray icon, autostart and multi-display handling
- [x] Shader (WGSL), video (Media Foundation) and image wallpapers
- [x] Automatic pause rules, frame-rate limits
- [x] Desktop app: library, drag to display, drop-to-import, settings, English and Polish
- [x] `piko` command line
- [x] Installer

**Next (0.2 to 0.3)**
- [ ] Wallpaper properties in the app (sliders, colours), audio reactivity
- [ ] Web wallpapers in a sandbox
- [ ] Playlists and schedules
- [ ] `.piko` packages and an online gallery
- [ ] Import of video and web wallpapers from a local Wallpaper Engine folder
- [ ] Signed releases, automatic updates, winget package

**Later**
- [ ] Linux (Wayland layer-shell and X11), macOS
- [ ] Scene engine: layers, particles, parallax
- [ ] HDR

The full plan (in Polish) is in [`docs/PLAN.md`](docs/PLAN.md).

## Building from source

Requirements: Windows 10 or 11, the [Rust](https://rustup.rs) stable toolchain with the MSVC
build tools, [Node.js](https://nodejs.org) 22 or newer and [pnpm](https://pnpm.io).

```sh
cargo build --release               # the engine (piko-daemon) and the CLI (piko)

cd apps/desktop
pnpm install
pnpm tauri dev                      # run the app in development
pnpm tauri build                    # build the installer
```

`pnpm tauri build` builds the engine and CLI as well and puts all three programs in one
installer under `apps/desktop/src-tauri/target/release/bundle/nsis/`.

## Architecture

```
piko (CLI) ─┐                                     ┌─ shader / image: wgpu (Direct3D 12)
            ├─ JSON over named pipe ─► piko-daemon ┤
desktop app ┘   (app runs on demand)   (always on) └─ video: Media Foundation
```

The engine is the only process that runs all the time. It owns one window per display, placed
behind the desktop icons, plus the playback rules and the library. Every wallpaper type gets
the cheapest path that works for it: a static image renders once and then idles, and video
does not go through the 3D pipeline at all.

| Path | Purpose |
|---|---|
| `crates/piko-core` | Manifest, configuration and wallpaper library |
| `crates/piko-ipc` | IPC protocol, client and server transport |
| `crates/piko-platform` | Desktop integration: displays, windows behind the desktop icons |
| `crates/piko-render` | wgpu renderer for shader and image wallpapers |
| `crates/piko-video` | Hardware-accelerated video playback |
| `crates/piko-rules` | Playback rules: when wallpapers run, throttle or pause |
| `crates/piko-daemon` | The engine (binary `piko-daemon`) |
| `crates/piko-cli` | The command-line client (binary `piko`) |
| `apps/desktop` | The desktop app (Tauri 2, Svelte 5) |
| `examples/wallpapers` | The bundled wallpapers |
| `spec/` | Wallpaper format specification |
| `docs/adr/` | Architecture decision records |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Please read the [Code of Conduct](CODE_OF_CONDUCT.md),
and report security issues as described in [SECURITY.md](SECURITY.md), not in public issues.

## License

The application (everything in this repository unless stated otherwise) is licensed under the
[GNU General Public License v3.0 or later](LICENSE).

The wallpaper format specification (`spec/`) and the example wallpapers (`examples/`) are
licensed under either of [MIT](spec/LICENSE-MIT) or [Apache-2.0](spec/LICENSE-APACHE), at your
option, so that wallpapers and third-party tools built on them carry no copyleft obligations.

Piko Wallpaper is an independent project. It is not affiliated with, endorsed by or connected
to Wallpaper Engine or its developers. "Wallpaper Engine" is a trademark of its respective
owner.
