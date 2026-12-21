<div align="center">

<img src="apps/desktop/app-icon.svg" width="96" alt="">

# Piko Wallpaper

**Live wallpapers for Windows, without the weight.**<br>
Shaders, videos, pictures and web pages behind your desktop icons.<br>
Free, open source, no Steam and no account.

[![Latest release](https://img.shields.io/github/v/release/fursonek/piko-wallpaper?label=release&color=6672f5)](https://github.com/fursonek/piko-wallpaper/releases/latest)
[![CI](https://github.com/fursonek/piko-wallpaper/actions/workflows/ci.yml/badge.svg)](https://github.com/fursonek/piko-wallpaper/actions/workflows/ci.yml)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-6672f5)
![Engine written in Rust](https://img.shields.io/badge/engine-Rust-6672f5)
![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-6672f5)

**[Download for Windows](https://github.com/fursonek/piko-wallpaper/releases/latest)** · [Website](https://fursonek.github.io/piko-wallpaper/) · [How light is it?](#how-light-is-it) · [Command line](#command-line) · [Make your own](#make-your-own-wallpaper)

<br>

<img src="docs/images/hero.webp" width="880" alt="A shader wallpaper with the clock on the desktop, and the Piko Wallpaper app in front of it">

</div>

<br>

I wanted animated wallpapers without Steam, without a store account and without something
in the background chewing on my GPU while I play. So I wrote a small engine in Rust and an
app to drive it. It stops drawing whenever you can't see the wallpaper, and when it stays
hidden for a while it lets go of its memory as well.

<table>
<tr>
<td align="center" width="25%"><h3>38× smaller</h3><sub>download than Lively<br>(5.5 MB vs 208 MB)</sub></td>
<td align="center" width="25%"><h3>−90% memory</h3><sub>next to Lively, one video on three monitors<br>(116 MB vs 1,146 MB)</sub></td>
<td align="center" width="25%"><h3>0 MB</h3><sub>video memory once a wallpaper<br>has been covered for 10 s (Lively: 637 MB)</sub></td>
<td align="center" width="25%"><h3>26</h3><sub>wallpapers in the box,<br>a few kilobytes each</sub></td>
</tr>
</table>

## What it does

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/images/icons/sparkles.svg" width="24" height="24" alt=""><br>
<b>Shaders, video, pictures, web</b><br>
WGSL shaders drawn live on the GPU, videos decoded in hardware, pictures that cost nothing
once they're up, and web pages in a sandbox.
</td>
<td width="33%" valign="top">
<img src="docs/images/icons/circle-pause.svg" width="24" height="24" alt=""><br>
<b>Stops when you can't see it</b><br>
A fullscreen game, a maximized window, a locked PC, a laptop on battery, or any app you pick.
After ten seconds hidden, a wallpaper hands back its video memory too.
</td>
<td width="33%" valign="top">
<img src="docs/images/icons/monitor.svg" width="24" height="24" alt=""><br>
<b>Every monitor on its own</b><br>
A different wallpaper and scaling per display, laid out in the app the way they sit on your
desk. One video on three monitors is decoded once.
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
<img src="docs/images/icons/list-video.svg" width="24" height="24" alt=""><br>
<b>Playlists and a schedule</b><br>
A new wallpaper every so often, in order or shuffled, or a different one for each time of
day. It waits while wallpapers are paused.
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

Also: music-reactive wallpapers, settings per wallpaper, frame-rate limits, updates from
inside the app, start with Windows, light and dark themes, English and Polish.

## A look around

<table>
<tr>
<td width="50%"><img src="docs/images/details.webp" alt="A wallpaper's details, with its settings"></td>
<td width="50%"><img src="docs/images/clock.webp" alt="The clock settings with a live preview"></td>
</tr>
<tr>
<td align="center"><sub>Every wallpaper has its own settings, and goes on one display or all</sub></td>
<td align="center"><sub>The clock, with a live preview</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/playlist.webp" alt="The playlist settings"></td>
<td width="50%"><img src="docs/images/performance.webp" alt="The performance settings and pause rules"></td>
</tr>
<tr>
<td align="center"><sub>A playlist, or a wallpaper for each time of day</sub></td>
<td align="center"><sub>When wallpapers pause, slow down or keep going</sub></td>
</tr>
</table>

### 26 wallpapers in the box

All of them are shaders, a few kilobytes each, and all of them are in
[`examples/wallpapers`](examples/wallpapers) for you to read and change. Each has a speed
setting, and some have colours to pick.

Six of them play along with the mouse. Pond ripples where you click the desktop, Comet
drags a tail of light behind the cursor, Needles all point at it, Lantern lights a night
forest from wherever it is, Dots swell under it, and Fireworks goes off when you click.
Two move to whatever your computer is playing: Spectrum is a row of bars, Pulse a ring that
beats with the bass. The engine listens to the sound output only while one of them is on
screen, and never to a microphone.

<img src="docs/images/wallpapers.webp" alt="The 26 bundled wallpapers">

## How light is it?

The engine is one small background process. The app is a separate process that only exists
while its window is open. Each kind of wallpaper takes the cheapest way onto the screen, and
anything nobody can see is stopped.

<table>
<tr>
<td align="center" width="25%"><h3>−90%</h3><sub><b>memory</b> next to Lively,<br>one video on three monitors<br>(116 MB vs 1,146 MB)</sub></td>
<td align="center" width="25%"><h3>−69%</h3><sub><b>video memory</b> next to Lively,<br>the same video<br>(197 MB vs 637 MB)</sub></td>
<td align="center" width="25%"><h3>−64%</h3><sub><b>GPU video decoder</b> load,<br>because the video is decoded once<br>(6.7% vs 18.8%)</sub></td>
<td align="center" width="25%"><h3>−99%</h3><sub><b>memory while paused</b>,<br>say under a fullscreen game<br>(10 MB vs 1,128 MB)</sub></td>
</tr>
</table>

Against Wallpaper Engine's estimated\* numbers, the same video on three monitors comes to
about 74% less memory and 51% less video memory, and a paused wallpaper to about 98% less
memory and no video memory at all.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/footprint-dark.svg">
  <img src="docs/images/footprint-light.svg" width="880" alt="Memory and video memory Piko Wallpaper and Lively Wallpaper use in five situations on the same PC, with estimates for Wallpaper Engine">
</picture>

To have something to hold the numbers against, I ran [Lively Wallpaper](https://github.com/rocksdanister/lively),
the other free and open-source option, on the same PC with the same files: Ryzen 7 9800X3D,
Radeon RX 7900 XTX, Windows 11, one 2560×1440 and two 1920×1080 monitors. The video is
1080p H.264 at 30 fps, the photo a 3840×2160 JPEG. It's one machine, not a benchmark.

Each cell is memory / video memory. Under the other apps' numbers is how much less Piko
holds.

| What's on screen | Piko | Lively 2.2.1 | Wallpaper Engine\* |
|---|---|---|---|
| Nothing, the app is just running | **3 / 0 MB** | 142 / 36 MB<br>**Piko −98% / −100%** | no published data |
| A 4K photo on 3 monitors | **7 / 0 MB** | 1,145 / 664 MB<br>**Piko −99% / −100%** | no published data |
| A video on 1 monitor | **117 / 127 MB** | 499 / 262 MB<br>**Piko −77% / −52%** | ~250 / ~150 MB<br>Piko about −53% / −15% |
| The same video on 3 monitors | **116 / 197 MB** | 1,146 / 637 MB<br>**Piko −90% / −69%** | ~450 / ~400 MB<br>Piko about −74% / −51% |
| That video, paused for 10 s | **10 / 0 MB** | 1,128 / 637 MB<br>**Piko −99% / −100%** | ~450 / ~400 MB<br>Piko about −98% / −100% |

\* Wallpaper Engine is not measured; these are my estimates from numbers published online
and from its own documentation, for its default settings. See
[how they're worked out](#wallpaper-engine-estimates) below.

| The same video on 3 monitors | Piko | Lively | Piko next to Lively |
|---|---|---|---|
| Processes | 1 | 5, with one mpv player per monitor | **5× fewer** |
| CPU | 0.3% | 0.5% | **−40%** |
| GPU video decoder | 6.7% | 18.8% | **−64%** |
| GPU 3D | 4.0% | 6.1% | **−34%** |

| What you install | Piko | Lively | Piko next to Lively |
|---|---|---|---|
| Download | 5.5 MB | 208 MB | **38× smaller** |
| On disk | 18 MB | 396 MB | **22× smaller** |

Memory is the commit size from Task Manager's Details tab, added up over every process
each app starts; the "Memory" column on the Processes tab only counts what Windows keeps in
RAM at that moment, so it shows less. CPU is a share of the whole processor. Both control
panels were closed. Lively 2.2.1 ran with its default settings, except that it was told to
keep playing while another window is in front, which is how Piko's numbers were taken too.
"Paused" means each app's own pause, the same thing that happens when a game goes
fullscreen.

<a id="wallpaper-engine-estimates"></a>
**Wallpaper Engine estimates.** It's paid and I haven't measured it, so its column is worked
out from what's published:

- **A video on 1 monitor, ~250 / ~150 MB.** Published figures for one video wallpaper run
  from about 110 MB ([Unknown Tech](https://unknown-technology.com/learn-the-truth-about-how-windows-customization-really-impacts-your-system/))
  to 320 MB ([ColorWall](https://github.com/Colorwall/Colorwall)). Those come from Task
  Manager's Processes tab, which shows less than the commit size used here, so I put it in
  the upper half. A [1080p test](http://www.todayhumor.co.kr/board/view.php?no=331876&table=computer)
  saw video memory go up by 88 MB, and on this PC a Media Foundation player, the kind
  Wallpaper Engine uses, held 127 to 171 MB for this video.
- **The same video on 3 monitors, ~450 / ~400 MB.** By default each monitor gets its own
  copy of the wallpaper, so each decodes the video itself; they share one process, so the
  process's own overhead isn't tripled. "Clone single wallpaper" draws it once and lets
  Windows copy it to the other monitors
  ([developer on Steam](https://steamcommunity.com/app/431960/discussions/2/3557193237108466113/)),
  which should bring it close to the one-monitor numbers.
- **Paused, ~450 / ~400 MB.** When a game goes fullscreen it pauses by default, and its
  developers say a paused wallpaper keeps everything in memory. Only the "Stop (free
  memory)" setting lets go of it
  ([help page](https://help.wallpaperengine.io/en/performance/game.html),
  [developer on Steam](https://steamcommunity.com/app/431960/discussions/1/3716062344551073559)).
- **Nothing on screen and a 4K photo:** I found no published numbers, so there's no estimate.

For scale, its [Steam page](https://store.steampowered.com/app/431960/Wallpaper_Engine/)
asks for at least 1 GB of RAM and recommends a graphics card with 2 GB of video memory, and
its [editor docs](https://docs.wallpaperengine.io/en/scene/performance/texture.html) ask
scene wallpapers to stay around 300 MB of video memory. If you have it and measure it the
way the table above was measured, I'll replace the estimates with the real numbers.

Why Piko comes out lighter:

- **A video is decoded once**, however many monitors show it. Lively starts a player per
  monitor, so it decodes the same file three times.
- **Pictures and the clock never open a GPU device.** They're drawn once in software and
  handed to Windows to show, so the graphics driver isn't even loaded for them.
- **A covered wallpaper lets go.** After ten seconds paused it's swapped for a still of its
  last frame, and its decoder or GPU device is closed. When it comes back, it picks up from
  the same frame. Lively's pause stops the frames, but its players keep their memory.
- **Video buffers stay at the video's own size** when it's stretched to a bigger screen;
  the compositor scales it for free.
- **The video thread sleeps until the next frame is due**, instead of waking up on every
  refresh of every monitor.

Shaders are drawn on the GPU 60 times a second, so they cost what they cost (about 1% CPU,
185 MB of video memory on three monitors); the frame-rate limit in Settings is the knob for
that. Web wallpapers bring a whole browser engine with them (WebView2), which is why none
is bundled: three of them take about 600 MB across the browser's processes.

<details>
<summary>Piko 0.3.0 and 0.4.0</summary>

<br>

The same PC, the engine alone, 60 fps limit, release builds. The first number is 0.3.0, the
bold one is 0.4.0.

| What's on screen | CPU | Memory | Video memory |
|---|---|---|---|
| Nothing, the engine just waits | 0% | 3 MB | 0 MB |
| The clock on every monitor | 0% | 86 → **8 MB** | 40 → **0 MB** |
| A picture on 3 monitors | 8.5 → **0%** | 292 → **7 MB** | 232 → **0 MB** |
| A video on 1 monitor | 0.28 → **0.24%** | 118 → **117 MB** | 171 → **127 MB** |
| The same video on 3 monitors | 0.57 → **0.32%** | 334 → **116 MB** | 457 → **197 MB** |
| Video and clock on 3 monitors | 0.52 → **0.28%** | 415 → **122 MB** | 490 → **197 MB** |
| 3 different videos | 0.48 → **0.51%** | 348 → **349 MB** | 487 → **443 MB** |
| A shader on 3 monitors | about 1% | 226 MB | 185 MB |
| Video and clock, paused 10 s | 0% | 421 → **15 MB** | 494 → **0 MB** |
| A shader on 3 monitors, paused 10 s | 0% | 226 → **24 MB** | 185 → **0 MB** |

In 0.3.0 a picture also kept one CPU core busy on Radeon cards: the driver spins on a new
swap chain until it has been presented a few dozen times, and a picture is presented once.
Now a picture never opens a swap chain at all.

</details>

## Install

Grab `Piko.Wallpaper_x.y.z_x64-setup.exe` from the
[Releases](https://github.com/fursonek/piko-wallpaper/releases/latest) page and run it. It
installs for your user only, so it doesn't need admin rights, and it updates itself from
inside the app.

The installer isn't code-signed yet, which means SmartScreen will warn you about an unknown
publisher. Click "More info", then "Run anyway". Signing is on the list.

To uninstall, use Settings > Apps > Installed apps. Your library and settings live in
`%APPDATA%\piko\PikoWallpaper`; delete that folder if you want them gone too.

> [!NOTE]
> Piko Wallpaper is young. It should run on Windows 10 and 11, but I mostly test it on
> Windows 11. Until 1.0, the wallpaper format and the IPC protocol can still change.

## Using it

Open Piko Wallpaper from the Start menu. Your monitors are at the top of the window and the
library is below them.

- Drag a wallpaper onto a monitor to set it. Selecting it and pressing "Set wallpaper", or
  double-clicking it, works too.
- Drop images, videos or `.wgsl` files on the window to add your own.
- Open **Discover** in the sidebar to find more. Click a result to add it to the library, or
  double-click to put it straight on the desktop.
- Settings has the playlist, the clock, and the rules for when wallpapers pause. The clock
  goes wherever you click on the screen preview, and the desktop follows as you change it.
- The pause button at the bottom of the sidebar (or in the tray menu) stops everything.

Closing the window doesn't stop your wallpapers. The engine keeps running in the background
with an icon in the notification area, and you quit it from there.

<details>
<summary><b>Where Discover gets wallpapers</b></summary>
<br>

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

</details>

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

### When something goes wrong

If a monitor stays empty, the app and `piko status` say why. The engine also writes a log to
`%APPDATA%\piko\PikoWallpaper\data\logs\daemon.log`, which is the most useful thing to attach
to a [bug report](https://github.com/fursonek/piko-wallpaper/issues/new/choose). The settings
are in `config.toml` one folder up. You can edit it by hand while the engine isn't running.

## Make your own wallpaper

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
[`examples/wallpapers`](examples/wallpapers) are a good place to start if you'd rather tweak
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

A wallpaper can also be a web page: a folder with an `index.html` and a small manifest.
[`examples/web-wallpapers`](examples/web-wallpapers) has one to start from. It runs boxed
in: it reads its own folder and nothing else, and stays off the network unless its manifest
asks for it.

## Piko, Wallpaper Engine and Lively

Wallpaper Engine is the reason most people know live wallpapers exist, and it does far more
than Piko does today. Lively is the free, open-source one most people find next. Piko is for
people who want the simple part of that, for free, in the open, and light.

| | Piko Wallpaper | Wallpaper Engine | Lively Wallpaper |
|---|---|---|---|
| Price | Free | Paid | Free |
| Source code | Open, GPL-3.0-or-later | Closed | Open, GPL-3.0 |
| How you get it | A 5.5 MB installer, no account | Steam, with a Steam account | A 208 MB installer or the Microsoft Store |
| Engine | Native, in Rust | Closed | .NET, with mpv and WebView2 |
| A video on 3 monitors | [116 MB memory, 197 MB video memory](#how-light-is-it) | [~450 MB memory, ~400 MB video memory, estimated\*](#wallpaper-engine-estimates) | [1,146 MB memory, 637 MB video memory](#how-light-is-it) |
| Wallpaper format | Open and documented: a folder with a TOML file | Its own format, made in its editor | Its own: a folder with a JSON file |
| Native code in wallpapers | Never. Packages are data only | Application wallpapers can run programs | Application wallpapers can run programs |
| Scripting | A CLI that covers everything, with JSON output | Command-line switches | Command-line controls |
| Wallpapers to pick from | 26 bundled, plus a few online sources | The Steam Workshop | 12 bundled, plus any video, page or YouTube link |
| Scene wallpapers and an editor | Not yet | Yes | No |
| Web wallpapers | Yes, sandboxed | Yes | Yes |
| Audio-reactive wallpapers | Yes | Yes | Yes |
| Playlists | Yes | Yes | No |
| Platforms | Windows now, Linux and macOS later | Windows, with an Android companion | Windows |

If you already own Wallpaper Engine, you don't have to choose: Discover reads the video
wallpapers Steam has already downloaded for it and imports them from disk.

## Roadmap

- [ ] `.piko` packages and an online gallery
- [ ] Signed releases and a winget package
- [ ] Linux (Wayland and X11) and macOS
- [ ] Scene wallpapers with layers, particles and parallax
- [ ] HDR

What's already in each version is in the [changelog](CHANGELOG.md).

## How it fits together

```
piko (CLI)  ─┐                                            ┌─ shaders: wgpu (Direct3D 12)
             ├── JSON over a named pipe ──► piko-daemon ──┼─ video: Media Foundation
desktop app ─┘                                            ├─ pictures, clock: DirectComposition
                                                          └─ web: WebView2
```

The engine is the only thing that runs all the time. It owns one window per monitor behind the
desktop icons, the pause rules and the library. The app and the CLI are just two clients of the
same local protocol.

<details>
<summary><b>What's where in this repository</b></summary>
<br>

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
| `site/` | The project website |

</details>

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
