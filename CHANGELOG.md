# Changelog

All notable changes to Piko Wallpaper are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/). Until 1.0, minor versions may break the wallpaper
format and the IPC protocol.

## [Unreleased]

## [0.5.0] - 2026-12-22

### Added

- The app and `piko status` say why a monitor has no wallpaper when the one it was given
  cannot be shown.

### Changed

- GLSL files (`.glsl`, `.frag`) are refused when they are added, with a message that says
  why. They were accepted before, but only WGSL shaders can be shown.
- A web wallpaper that stays paused for more than ten seconds gives back memory it does
  not need while it waits, and the engine stops listening to the sound output for it.
- The menu of the tray icon is in the language chosen in the settings: English or Polish.

### Fixed

- Importing a wallpaper folder no longer deletes the installed version first. An import
  that fails halfway leaves it as it was, and importing a folder out of the library itself
  does not wipe it.
- A `config.toml` that cannot be read is kept as `config.invalid.toml` instead of being
  overwritten with the defaults, and values out of range in a hand-edited file are
  corrected.
- Starting the engine a second time no longer empties the log of the one that is running.
  The log of the previous run is kept as `daemon.previous.log`, and crashes are written to
  the log.
- The engine no longer ends when the graphics driver is updated or reset. The wallpapers
  that were on screen are started again, a few times at growing intervals, and so are ones
  that could not be shown because Explorer was restarting or a file was missing.
- Importing a new version of a wallpaper folder updates it where it is already on screen.
- A video that cannot be played is also taken off monitors plugged in later.
- The settings of a web wallpaper are shown in the app, text ones included. They could
  only be changed with `piko prop`.
- Double-clicking a result in Discover puts it on the desktop once it is downloaded,
  instead of only adding it to the library.
- Settings changed with `piko` while the app is open show up in it when it is focused.
- Videos follow the reduced frame rate of the "Throttle" rules, and a new frame rate
  limit, while they play. Both only reached shaders; a video kept the limit it was started
  with.
- Wallpapers pause while the displays are switched off to save power. Nothing was visible,
  but shaders and videos went on being drawn.
- Shaders keep moving smoothly when they have been on screen for days. Their clock lost
  precision until, after a day and a half on a 240 Hz monitor, they stood still.
- A web wallpaper can cancel an animation frame it requested while paused;
  `cancelAnimationFrame` had no effect on those.
- A video inside a web wallpaper is read in parts. Every request for a piece of it used to
  load the whole file into memory.
- Web wallpapers whose entry file has a space, `#` or `%` in its name, or starts with
  `./`, open.
- Photos taken with the camera turned are shown upright. The rotation stored in the file
  was ignored.
- Discover finds Wallpaper Engine's wallpapers when Steam is installed outside Program
  Files.
- While the engine starts, the app says so instead of showing an empty library and no
  displays.

## [0.4.0] - 2026-12-17

### Changed

- Wallpapers take far less memory. A video shown on several monitors is decoded once, its
  thread sleeps until the next frame is due instead of waking on every refresh, and its
  buffers stay at the video's own size when it is scaled up. Pictures and the clock are
  drawn in software and shown through DirectComposition, without opening a GPU device. On
  a PC with three monitors, a video with a clock on each went from 490 to 197 MB of video
  memory and from 415 to 122 MB of memory.
- A wallpaper that stays paused for more than ten seconds is swapped for a still of its last
  frame and closes its decoder or GPU device, so a paused desktop holds no video memory. It
  carries on from the same frame when it resumes.

### Fixed

- A picture wallpaper kept one CPU core busy on AMD Radeon graphics. The driver spins on a
  new swap chain until it has been presented a few dozen times, which a picture never was.
- An engine started with `PIKO_SOCKET_NAME` set, as development and test instances are, no
  longer changes the "Start with Windows" setting.

## [0.3.0] - 2026-12-07

### Added

- Web wallpapers. A wallpaper of type `web` is an HTML page shown in WebView2. It is served
  from its own folder through `piko://`, cannot reach the network without the `network`
  permission, and cannot navigate away, open windows or download. Pages get `window.piko`
  with the wallpaper's properties, the pause state and, with the `audio` permission, the
  sound spectrum; pages written for Wallpaper Engine's property and audio listeners work
  as they are. Constellation in `examples/web-wallpapers` shows how.
- Wallpapers that react to sound. A shader that asks for the `audio` permission gets the
  loudness of what the computer is playing, overall and in 64 frequency bands. The engine
  listens to the sound output only while such a wallpaper is on screen, and never to a
  microphone. Two new wallpapers use it: Spectrum and Pulse.
- Updates from inside the app. Settings shows when a newer version is out and installs it
  with one click; the download is only run if its signature matches the key built into the
  app. The check at startup can be switched off. Versions up to 0.2.0 do not have this and
  need the new installer once.
- Playlists and a schedule. The engine can move on to the next wallpaper every so many
  minutes, in order or at random, or show a given wallpaper from a given time of day. It
  waits while wallpapers are paused, so nothing is loaded behind a fullscreen game. Both
  are set up in Settings. The tray menu has "Next wallpaper", and the command line has
  `piko next` and `piko playlist`.
- Discover: LiveWallpapers4Free and DesktopHut as sources of looping video wallpapers. No
  account or key is needed.
- Discover: Coverr as a source of stock videos, through its API and with the user's own free
  key. It has not been run against the live service yet. The Coverr logo in the app is
  theirs and is shown because their API terms ask for it.

### Changed

- Settings is split into pages (General, Playlist, Clock, Performance, About) instead of one
  long list.

### Fixed

- The About box showed version 0.1.0 whatever version was installed.

## [0.2.0] - 2026-12-07

### Added

- Wallpaper properties. A shader wallpaper can declare sliders, switches, colours and lists
  of choices in its manifest and read them as `piko_props`. The app shows them in the details
  panel, `piko prop` reads and changes them from the command line, and a change reaches the
  wallpaper on the desktop without restarting it.
- Shaders can react to clicks and to the path of the cursor: `piko.clicks` holds the last
  eight clicks on the desktop, `piko.trail` where the cursor has been for the last second,
  and `piko.mouse_down` whether the button is held.
- Six interactive wallpapers built on that: Pond, Comet, Needles, Lantern, Dots and
  Fireworks. That makes 24 bundled wallpapers.
- Every bundled wallpaper has a speed setting. Outrun, Cipher and Fireflies also let you
  pick their colours.

### Changed

- Bundled wallpapers are updated when a newer version of them ships with the engine.
- Property values are stored per wallpaper under `[properties]` in the config, no longer per
  monitor. The per-monitor table was never used and is ignored.

## [0.1.0] - 2026-12-07

The first version. Windows 10 and 11.

### Added

- The engine (`piko-daemon`): a background process that shows wallpapers behind the desktop
  icons, one window per display, including the desktop layout of Windows 11 24H2 and later.
- Shader wallpapers written in WGSL, with time, resolution and cursor inputs.
- Video wallpapers through Media Foundation, with hardware decoding and looping.
- Image wallpapers with four fit modes: cover, contain, stretch and center.
- Playback rules that pause or throttle wallpapers when a fullscreen or maximized window
  covers a display, on battery, in battery saver, when the session is locked or remote, and
  while chosen apps are running.
- A frame-rate limit, and a separate limit for the throttled state.
- 18 bundled shader wallpapers. New ones added in later versions install themselves;
  wallpapers you delete stay deleted.
- Thumbnails rendered automatically for shader wallpapers.
- The desktop app: library with search and type filters, a to-scale view of the displays,
  drag a wallpaper onto a display, import by dropping files, settings, light and dark themes,
  Acrylic, Mica or solid window backdrop, English and Polish.
- Discover: search wallpapers on MotionBGs, Wallhaven, Pexels and Pixabay from inside the app
  and add them to the library, with previews on hover and download progress. Pexels and
  Pixabay use the user's own free API key.
- Import of video wallpapers that Wallpaper Engine already downloaded from the Steam Workshop.
- A clock drawn over the wallpaper, behind the desktop icons. It can use any installed font,
  weight and colour, with adjustable size, letter spacing, shadow and an optional dark panel
  behind it; nine positions with fine offsets; optional seconds; a long, short, numeric or
  custom date above or below the time; the region's time format or a fixed 12/24-hour one.
  It works with or without a wallpaper set.
- The `piko` command line, with `--json` output for scripting.
- A notification-area icon to open the app, pause and quit.
- Start with Windows (off by default).
- An installer that installs for the current user without administrator rights.

### Known limitations

- The installer is not code-signed, so SmartScreen warns on first run.
- Looping video has a brief hitch (about two frames) at the loop point.
- No HDR output; HDR videos are tone-mapped by the system decoder.
- Wallpaper properties declared in a manifest are parsed but cannot be changed in the app yet.
- Discover reads MotionBGs from its web pages, which may stop working when the site changes.
  The Pexels and Pixabay sources follow the services' documented APIs but have not been run
  against the live services yet.
- Scene, web and application wallpapers of Wallpaper Engine cannot be imported.
- Web and scene wallpapers are defined in the format but not implemented.

[0.5.0]: https://github.com/fursonek/piko-wallpaper/releases/tag/v0.5.0
[0.4.0]: https://github.com/fursonek/piko-wallpaper/releases/tag/v0.4.0
[0.3.0]: https://github.com/fursonek/piko-wallpaper/releases/tag/v0.3.0
[0.2.0]: https://github.com/fursonek/piko-wallpaper/releases/tag/v0.2.0
[0.1.0]: https://github.com/fursonek/piko-wallpaper/releases/tag/v0.1.0
