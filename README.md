<div align="center">

<img src="apps/desktop/app-icon.svg" width="112" alt="">

# Piko Wallpaper

**Live wallpapers for Windows, without the weight.**<br>
Shaders, videos and images behind your desktop icons. Free and open source.

[![CI](https://github.com/fursonek/piko-wallpaper/actions/workflows/ci.yml/badge.svg)](https://github.com/fursonek/piko-wallpaper/actions/workflows/ci.yml)
![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-6672f5)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-6672f5)
![Engine written in Rust](https://img.shields.io/badge/engine-Rust-6672f5)

[Website](https://fursonek.github.io/piko-wallpaper/) · [Install](#install) · [Features](#features) · [Piko and Wallpaper Engine](#piko-and-wallpaper-engine) · [Command line](#command-line) · [Roadmap](#roadmap)

<br>

<img src="docs/images/library.webp" width="880" alt="The library, with the monitors on top">

</div>

<br>

I wanted animated wallpapers without Steam, without a store account and without something
sitting in the background chewing on my GPU while I play a game. So I wrote a small engine in
Rust and an app to drive it. It pauses itself whenever you can't see the wallpaper anyway,
which turns out to be most of the time.

> [!NOTE]
> This is 0.1, the first public version. It should run on Windows 10 and 11, but so far I've
> only tested it on Windows 11 (25H2). Expect rough edges, and expect the wallpaper format and
> the IPC protocol to change before 1.0.

## Features

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/images/icons/sparkles.svg" width="24" height="24" alt=""><br>
<b>Shaders, video, images</b><br>
WGSL shaders rendered live on the GPU, videos decoded in hardware, and plain pictures that
cost nothing once they are drawn.
</td>
<td width="33%" valign="top">
<img src="docs/images/icons/circle-pause.svg" width="24" height="24" alt=""><br>
<b>Pauses when you can't see it</b><br>
A fullscreen game, a maximized window, a locked PC, a laptop on battery, or any app you pick.
A hidden wallpaper does no GPU work at all, and after a few seconds it gives its video memory
back too.
</td>
<td width="33%" valign="top">
<img src="docs/images/icons/monitor.svg" width="24" height="24" alt=""><br>
<b>Every monitor on its own</b><br>
A different wallpaper and scaling per display, laid out in the app the way they sit on your
desk.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/images/icons/compass.svg" width="24" height="24" alt=""><br>
<b>Discover</b><br>
Search a few online sources from inside the app and add what you like with one click. It also
picks up the videos Wallpaper Engine already downloaded.
</td>
<td valign="top">
<img src="docs/images/icons/clock.svg" width="24" height="24" alt=""><br>
<b>A clock on the desktop</b><br>
Drawn on the wallpaper, behind the icons, in any installed font. Colour, size, shadow, date
format and position are yours to set.
</td>
<td valign="top">
<img src="docs/images/icons/hand-grab.svg" width="24" height="24" alt=""><br>
<b>Drag and drop</b><br>
Drop files on the window to import them. Drag a wallpaper onto a monitor to set it.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/images/icons/terminal.svg" width="24" height="24" alt=""><br>
<b>A real command line</b><br>
<code>piko</code> does everything the app does, with <code>--json</code> output for
scripts.
</td>
<td valign="top">
<img src="docs/images/icons/package-open.svg" width="24" height="24" alt=""><br>
<b>An open format</b><br>
A wallpaper is a folder with a <code>wallpaper.toml</code>. The
<a href="spec/wallpaper-format.md">spec</a> is in this repository and is not GPL.
</td>
<td valign="top">
<img src="docs/images/icons/shield-check.svg" width="24" height="24" alt=""><br>
<b>Wallpapers are data</b><br>
A package can't run native code. The engine treats everything in it as untrusted and never
touches the network.
</td>
</tr>
</table>

Also: frame-rate limits, start with Windows, light and dark themes, English and Polish.

### 26 wallpapers in the box

All of them are shaders, a few kilobytes each, and all of them are in
[`examples/wallpapers`](examples/wallpapers) for you to read and change. Each has a speed
setting, some have colours to pick.

Six of them play along with the mouse. Pond ripples where you click the desktop, Comet
drags a tail of light behind the cursor, Needles all point at it, Lantern lights a night
forest from wherever it is, Dots swell under it, and Fireworks goes off when you click.

Two move to whatever your computer is playing: Spectrum is a row of bars, Pulse a ring that
beats with the bass. The engine listens to the sound output only while one of them is on
screen, and never to a microphone.

<img src="docs/images/wallpapers.webp" alt="The bundled wallpapers">

A wallpaper can also be a web page: a folder with an `index.html` and a small manifest.
[`examples/web-wallpapers`](examples/web-wallpapers) has one to start from. A page costs
far more memory than a shader, because it brings a browser engine with it, so none is
bundled. It runs boxed in: it reads its own folder and nothing else, and stays off the
network unless its manifest asks for it.

### A closer look

<table>
<tr>
<td width="50%"><img src="docs/images/details.webp" alt="A wallpaper's details"></td>
<td width="50%"><img src="docs/images/clock.webp" alt="The clock settings"></td>
</tr>
<tr>
<td align="center"><sub>Details of a wallpaper, and which display it goes on</sub></td>
<td align="center"><sub>The clock, with a live preview</sub></td>
</tr>
</table>

## Piko and Wallpaper Engine

Wallpaper Engine is the reason most people know live wallpapers exist, and it does far more
than Piko does today. Piko is for people who want the simple part of that, for free, in the
open, and light. This is how the two differ right now.

| | Piko Wallpaper | Wallpaper Engine |
|---|---|---|
| Price | Free | Paid |
| Source code | Open, GPL-3.0-or-later | Closed |
| How you get it | An installer from this page, no account | Steam, with a Steam account |
| Wallpaper format | Open and documented: a folder with a TOML file | Its own format, made in its editor |
| Native code in wallpapers | Never. Packages are data only | Application wallpapers can run programs |
| Scripting | A CLI that covers everything, with JSON output | Command-line switches |

And where Wallpaper Engine is ahead:

| | Piko Wallpaper | Wallpaper Engine |
|---|---|---|
| Wallpapers to pick from | 26 bundled, plus a few online sources | The Steam Workshop |
| Scene wallpapers and an editor | Not yet | Yes |
| Web wallpapers | Yes, sandboxed | Yes |
| Audio-reactive wallpapers | Yes, for shaders | Yes |
| Playlists | Yes | Yes |
| Platforms | Windows now, Linux and macOS later | Windows, with an Android companion |

If you already own Wallpaper Engine, you don't have to choose: Discover reads the video
wallpapers Steam has already downloaded for it and imports them from disk.

I haven't measured the two side by side yet, so there is no performance claim in that table.
Piko's own numbers are [further down](#how-light-is-it).

## Install

Grab `Piko.Wallpaper_x.y.z_x64-setup.exe` from the
[Releases](https://github.com/fursonek/piko-wallpaper/releases) page and run it. It installs
for your user only, so it doesn't need admin rights.

The installer isn't code-signed yet, which means SmartScreen will warn you about an unknown
publisher. Click "More info", then "Run anyway". Signing is on the list.

To uninstall, use Settings > Apps > Installed apps. Your library and settings live in
`%APPDATA%\piko\PikoWallpaper`; delete that folder if you want them gone too.

## Using it

Open Piko Wallpaper from the Start menu. Your monitors are at the top of the window and the
library is below them.

- Drag a wallpaper onto a monitor to set it. Selecting it and pressing "Set wallpaper", or
  double-clicking it, works too.
- Drop images, videos or `.wgsl` files on the window to add your own.
- Open **Discover** in the sidebar to find more. Click a result to add it to the library, or
  double-click to put it straight on the desktop.
- Settings also has the playlist: pick the wallpapers that take part and how often they
  change, or switch to the schedule and give each time of day its own wallpaper.
- The clock lives in Settings. Turn it on, click where on the screen it should go, then play
  with the font and colours. The desktop updates as you change things.
- The pause button at the bottom of the sidebar (or in the tray menu) stops everything.

Closing the window doesn't stop your wallpapers. The engine keeps running in the background
with an icon in the notification area, and you quit it from there.

### Where Discover gets wallpapers

The app only goes online when you search or download something, and to ask GitHub whether a
newer version exists (this can be switched off in Settings). The engine itself never touches
the network.

| Source | What you get | Notes |
|---|---|---|
| [MotionBGs](https://motionbgs.com) | Looping video wallpapers | No account needed. The site has no API, so the app reads its pages, and this can break when the site changes. |
| [LiveWallpapers4Free](https://livewallpapers4free.com) | Looping video wallpapers, up to 8K | No account needed. Read through the site's public WordPress API. |
| [DesktopHut](https://www.desktophut.com) | Looping video wallpapers | No account needed. The site has no API, so the app reads its pages, and this can break when the site changes. |
| [Wallhaven](https://wallhaven.cc) | Still wallpapers | Public API, safe-for-work results only. |
| [Pexels](https://www.pexels.com) | Stock videos | Needs your own free API key. |
| [Pixabay](https://pixabay.com) | Stock videos | Needs your own free API key. |
| [Coverr](https://coverr.co) | Stock videos | Needs your own free API key, good for 50 searches an hour. |
| Wallpaper Engine | Video wallpapers you already have | Reads the Workshop items Steam has already downloaded. Nothing is fetched from Steam. Scene, web and application wallpapers aren't supported. |

Piko Wallpaper doesn't host or redistribute any of this. The wallpapers belong to their
authors and fall under the terms of the site they come from, so downloads are for your own
use. Every downloaded wallpaper keeps a link back to its source page.

### Command line

`piko` talks to the running engine:

```sh
piko start                          # start the engine in the background
piko set ~/Videos/waves.mp4         # import a file and show it on every monitor
piko set piko.outrun -m DISPLAY2    # show an installed wallpaper on one monitor
piko fit contain -m DISPLAY2        # cover | contain | stretch | center
piko status                         # engine state and monitors (ids come from here)
piko list                           # installed wallpapers
piko pause | resume | toggle
piko clock on | off | toggle
piko playlist on --every 20         # a new wallpaper every 20 minutes; --shuffle for random
piko next                           # move on to the next wallpaper now
piko prop piko.outrun               # the settings a wallpaper offers
piko prop piko.outrun speed 1.5     # change one; --reset goes back to the default
piko import a.png shaders/neon      # files or wallpaper folders
piko remove local.waves
piko config path | show
piko quit                           # stop the engine
```

Add `--json` to any command to get the engine's raw responses, one JSON object per line. Exit
codes are `0` for success, `1` for an error, `2` for bad usage and `3` when the engine isn't
running.

### Making your own shader wallpaper

A shader wallpaper is a single WGSL file with a `piko_main` function:

```wgsl
fn piko_main(frag_coord: vec2f) -> vec4f {
    let uv = frag_coord / piko.resolution;
    return vec4f(uv, 0.5 + 0.5 * sin(piko.time), 1.0);
}
```

Drop it on the app window or run `piko set my-shader.wgsl`. You get `piko.resolution`,
`piko.time`, `piko.delta`, `piko.frame` and `piko.mouse`, plus `piko.clicks` and `piko.trail`
for effects that react to clicks and to where the cursor has been; the details are in the
[format spec](spec/wallpaper-format.md). The bundled wallpapers in
[`examples/wallpapers`](examples/wallpapers) are a good starting point if you'd rather tweak
something than start from scratch.

To give people something to adjust, put the shader in a folder with a `wallpaper.toml` and
declare properties there. Each one shows up as a control in the app and as a field of
`piko_props` in the shader:

```toml
[properties.speed]
type = "slider"
label = "Speed"
min = 0.0
max = 3.0
default = 1.0
```

```wgsl
let t = piko.time * piko_props.speed;
```

Sliders, switches, colours and lists of choices are supported, and a change reaches the
running wallpaper without restarting it.

## How light is it?

The engine is a small background process. The app is a separate process that only exists
while its window is open, and a wallpaper nobody can see does no GPU work at all.

Here's what it uses on my machine (Windows 11, three monitors, Radeon RX 7900 XTX, release
build). That's one PC, not a proper benchmark, and I haven't compared it with other engines
yet.

| What's happening | CPU (share of one core) | Memory |
|---|---|---|
| Running, nothing on screen | 0% | ~15 MB |
| Wallpapers paused | 0% | same as before pausing |
| Only the clock | 0% | ~65 MB |
| One 1080p60 video | 2 to 4% | ~105 MB |
| Shaders at 60 fps | ~2.5% per monitor | 115 to 135 MB |

Most of that memory is the graphics device and the driver, which the engine only opens while
something is actually being shown. In a 12-minute run with three shader wallpapers, memory and
handle counts stayed flat.

Wallpaper packages can't run native code. They're just data (images, video, shader source),
and the engine treats them as untrusted. [SECURITY.md](SECURITY.md) has the details.

## Roadmap

Next (0.2 to 0.3):

- [x] Wallpaper properties in the app (sliders, colours)
- [x] Audio reactivity
- [x] Web wallpapers in a sandbox
- [x] Playlists and schedules
- [ ] `.piko` packages and an online gallery
- [x] Automatic updates
- [ ] Signed releases and a winget package

Later:

- [ ] Linux (Wayland and X11) and macOS
- [ ] Scene wallpapers with layers, particles and parallax
- [ ] HDR

What's already in each version is in the [changelog](CHANGELOG.md).

## Building from source

You'll need Windows 10 or 11, [Rust](https://rustup.rs) with the MSVC build tools,
[Node.js](https://nodejs.org) 22+ and [pnpm](https://pnpm.io).

```sh
cargo build --release               # the engine (piko-daemon) and the CLI (piko)

cd apps/desktop
pnpm install
pnpm tauri dev                      # run the app in development
pnpm tauri build                    # build the installer
```

`pnpm tauri build` also builds the engine and the CLI and packs all three into one installer
in `apps/desktop/src-tauri/target/release/bundle/nsis/`. More on the development setup in
[CONTRIBUTING.md](CONTRIBUTING.md).

## How it fits together

```
piko (CLI)  ─┐                                            ┌─ shaders: wgpu (Direct3D 12)
             ├── JSON over a named pipe ──► piko-daemon ──┼─ video: Media Foundation
desktop app ─┘                                            └─ images, clock: DirectComposition
```

The engine is the only thing that runs all the time. It owns one window per monitor behind the
desktop icons, the pause rules and the library. The app and the CLI are just two clients of the
same local protocol. Each wallpaper type takes the cheapest route that works: a still image is
drawn once and then sits idle, and video skips the 3D pipeline entirely.

| Path | What's in it |
|---|---|
| `crates/piko-core` | Wallpaper manifest, configuration and library |
| `crates/piko-ipc` | IPC protocol, client and server |
| `crates/piko-platform` | Desktop integration: monitors, windows behind the icons, still pictures |
| `crates/piko-render` | wgpu renderer for shader wallpapers; layout of image wallpapers |
| `crates/piko-video` | Hardware-accelerated video playback |
| `crates/piko-clock` | The clock drawn over the wallpaper |
| `crates/piko-web` | Web wallpapers: a sandboxed webview in the wallpaper window |
| `crates/piko-audio` | The spectrum of the sound output, for wallpapers that react to music |
| `crates/piko-rules` | When wallpapers run, slow down or pause |
| `crates/piko-daemon` | The engine (`piko-daemon.exe`) |
| `crates/piko-cli` | The command line (`piko.exe`) |
| `apps/desktop` | The app (Tauri 2 and Svelte 5) |
| `examples/wallpapers` | The bundled wallpapers |
| `spec/` | The wallpaper format |
| `docs/adr/` | Why some things are the way they are |

## Contributing

Bug reports from real machines help the most right now, especially from different Windows
builds, GPUs and monitor setups. If you want to send code, have a look at
[CONTRIBUTING.md](CONTRIBUTING.md) first. Please report security issues privately as described
in [SECURITY.md](SECURITY.md), not in public issues.

## License

The app, the engine and the CLI are [GPL-3.0-or-later](LICENSE).

The wallpaper format spec (`spec/`) and the example wallpapers (`examples/`) are under
[MIT](spec/LICENSE-MIT) or [Apache-2.0](spec/LICENSE-APACHE), your choice, so anything you
build on the format doesn't have to be GPL.

The icons in this README come from [Lucide](https://lucide.dev), under the ISC license.

Piko Wallpaper is an independent project and has nothing to do with Wallpaper Engine or its
developers. "Wallpaper Engine" is a trademark of its owner.
