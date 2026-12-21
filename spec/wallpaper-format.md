# Piko Wallpaper format, spec version 1

- Status: **draft**. Spec 1 is not frozen until Piko Wallpaper 1.0; breaking changes before
  then are possible and will be announced.
- Licence: this document is available under MIT OR Apache-2.0
  ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
- Reference implementation: `crates/piko-core/src/manifest.rs` (manifest) and
  `crates/piko-render` (shader convention).

The key words MUST, MUST NOT, SHOULD, SHOULD NOT and MAY are to be interpreted as described in
[RFC 2119](https://www.rfc-editor.org/rfc/rfc2119).

## 1. Overview

A wallpaper is a directory that contains a manifest named `wallpaper.toml` and the files it
references:

```
neon-rain/
├── wallpaper.toml     manifest (required)
├── main.wgsl          entry file (required, named by `entry`)
└── preview.webp       thumbnail (optional, named by `preview`)
```

The directory MAY contain any other files the wallpaper needs (textures, fonts, scripts).
An engine MUST NOT read files outside the wallpaper directory on behalf of the wallpaper.

### 1.1 Packages (`.piko`)

For distribution, a wallpaper directory is packed into a `.piko` file: a ZIP archive whose
root contains `wallpaper.toml` (the directory itself is not part of the archive paths).
Archive entries MUST NOT contain absolute paths, drive letters, `..` components or symbolic
links; an engine MUST reject a package with any such entry.

> Reference engine status: installing `.piko` packages is **not implemented yet**. Wallpaper
> directories and single media files can be imported.

### 1.2 Importing a single media file (informative)

Engines MAY accept a bare media file and generate a manifest for it. The reference engine
copies the file into a new wallpaper directory and writes a manifest with:

| Field | Value |
|---|---|
| `spec` | `1` |
| `id` | `local.<slug>` where `<slug>` is the file name without extension, lowercased, with every run of other characters than `a-z0-9` replaced by `-` (at most 64 characters, `wallpaper` if empty); `-2`, `-3`, ... is appended when the id is taken |
| `name` | file name without extension |
| `version` | `"1.0.0"` |
| `type` | from the extension, see the table below |
| `entry` | the file name |
| `preview` | the file name for images, absent otherwise |

An engine MAY generate a thumbnail for a wallpaper that declares no `preview` and record it
in the manifest. The reference engine does this for shader wallpapers: it renders one frame to
`preview.png` in the wallpaper directory and sets `preview = "preview.png"`.

| Extensions (case-insensitive) | `type` |
|---|---|
| `png`, `jpg`, `jpeg`, `webp`, `bmp`, `gif` | `image` |
| `mp4`, `webm`, `mkv`, `mov`, `m4v`, `avi`, `wmv` | `video` |
| `wgsl` | `shader` |
| `html`, `htm` | `web` |

## 2. The manifest

The manifest is a [TOML 1.0](https://toml.io/en/v1.0.0) document encoded as UTF-8.

### 2.1 Top-level keys

| Key | Type | Required | Default | Description |
|---|---|---|---|---|
| `spec` | integer | yes | | Spec version the wallpaper is written for. `1` for this document. |
| `id` | string | yes | | Globally unique, stable identifier. See 2.2. |
| `name` | string | yes | | Display name. MUST contain at least one non-whitespace character. |
| `version` | string | no | `"1.0.0"` | Version of the wallpaper. SHOULD be a [SemVer](https://semver.org) version. |
| `author` | string | no | none | Author name or handle. |
| `license` | string | no | none | Licence of the wallpaper's content, as an [SPDX expression](https://spdx.org/licenses/) such as `"CC-BY-4.0"` or `"CC0-1.0 OR MIT"`. Required for the online gallery. |
| `description` | string | no | none | Short description. |
| `type` | string | yes | | Wallpaper type: `image`, `video`, `shader`, `web` or `scene`. See section 4. |
| `entry` | string | yes | | Path of the entry file, relative to the wallpaper directory. See 2.3. |
| `preview` | string | no | none | Path of a preview image (PNG, JPEG or WebP recommended), relative to the wallpaper directory. See 2.3. |
| `tags` | array of strings | no | `[]` | Free-form tags for search, SHOULD be lowercase. |
| `permissions` | array of strings | no | `[]` | Capabilities the wallpaper requests. See section 3. |
| `properties` | table | no | `{}` | User-tweakable settings. See 2.4. |

Engines MUST ignore top-level keys they do not know. This is what allows additive changes
within a spec version (section 6).

### 2.2 Identifiers

`id` MUST:

- be 1 to 128 bytes long;
- consist only of lowercase ASCII letters `a-z`, digits `0-9`, `.`, `-` and `_`;
- not start or end with `.`;
- not contain `..`.

Published wallpapers SHOULD use a reverse domain name or a namespace the author controls,
for example `com.example.neon-rain` or `io.github.someone.neon-rain`. The `local.` prefix is
reserved for wallpapers generated from imported media files.

Two wallpapers with the same `id` are the same wallpaper: installing one replaces the other.

### 2.3 Paths

`entry` and `preview` MUST be relative paths that stay inside the wallpaper directory:

- not empty;
- no `:` anywhere (this excludes drive letters and alternate data streams);
- not absolute and without a root;
- every component is a normal name or `.`; `..` is not allowed.

Paths MUST use `/` as the separator. (`\` is treated as a separator on Windows and as an
ordinary character elsewhere, so it is not portable.) The file named by `entry` MUST exist
when the wallpaper is installed from a directory or package.

An engine MUST reject a manifest that violates any rule in 2.1 to 2.3, or that fails to
parse as TOML or to match the types in 2.1, and MUST NOT display such a wallpaper.

### 2.4 Properties

`properties` is a table of property declarations. The key is the property name; the value is a
table whose `type` key selects one of the variants below. Every variant requires `label`, the
human-readable name shown in the UI.

Property names SHOULD match `[a-z][a-z0-9_]*`, because they will be exposed to shader and
script code.

| `type` | Keys | Description |
|---|---|---|
| `slider` | `label` (string), `min` (float), `max` (float), `default` (float), `step` (float, optional) | A number in `min..=max`. Integers are accepted where floats are expected. `step`, when present, MUST be greater than 0. |
| `color` | `label` (string), `default` (string) | A colour; `default` is a `#rrggbb` hex string. |
| `bool` | `label` (string), `default` (boolean) | A switch. |
| `select` | `label` (string), `options` (array of strings), `default` (string) | One of `options`. |
| `text` | `label` (string), `default` (string, optional, `""`) | Free text. |

All keys listed without "optional" are required. The values MUST be consistent: `min < max`
and `min <= default <= max` for sliders, `default` MUST be one of `options` for selects, and a
colour default MUST be a valid `#rrggbb` string. Engines SHOULD fall back to a valid value
(clamp, first option, `#000000`) when they encounter an inconsistent declaration, and MAY
reject the manifest.

A property of an unknown `type` makes the whole manifest invalid for spec 1 engines (see
section 6).

The values a user chose are stored by the engine, not in the wallpaper, and apply to the
wallpaper on every monitor that shows it. A stored value that no longer fits the declaration
(for example after the author narrowed a slider's range) is replaced by the default.

Shader wallpapers read their properties from `piko_props` (section 4.3), web wallpapers from
`piko.properties` (section 4.4). Other types have no use for them.

```toml
[properties.speed]
type = "slider"
label = "Speed"
min = 0.1
max = 3.0
default = 1.0
step = 0.1

[properties.tint]
type = "color"
label = "Tint"
default = "#ff00aa"

[properties.rain]
type = "bool"
label = "Rain"
default = true

[properties.quality]
type = "select"
label = "Quality"
options = ["low", "medium", "high"]
default = "medium"

[properties.caption]
type = "text"
label = "Caption"
```

## 3. Permissions

A wallpaper gets no capability that it has not declared in `permissions`. Declaring a
permission is a request; the engine or the user MAY still deny it.

| Value | Capability |
|---|---|
| `audio` | Access to analysed system audio output (for example a frequency spectrum), for audio-reactive wallpapers. Never raw microphone input. |
| `network` | Network access. Only meaningful for `web` wallpapers; without it, a web wallpaper MUST NOT be able to make network requests. |
| `system-info` | Read-only system information such as CPU, memory or battery state. |

An unknown permission value makes the manifest invalid for spec 1 engines.

> Reference engine status: `audio` is offered to shader and web wallpapers (see 4.3 and 4.4)
> and `network` to web wallpapers (see 4.4). `system-info` is not offered yet and is only
> validated.

## 4. Wallpaper types

### 4.1 `image`

`entry` is a still image: PNG, JPEG, WebP, BMP or GIF. Engines detect the format from the file
content; for GIF only the first frame is shown. The image is scaled to the monitor according
to the user's fit setting (cover, contain, stretch or center). The engine renders it once and
does no further work until something changes.

```toml
spec = 1
id = "com.example.mountain-dawn"
name = "Mountain Dawn"
version = "1.0.0"
author = "Example Author"
license = "CC-BY-4.0"
description = "Alpine ridge at sunrise."
type = "image"
entry = "mountain.jpg"
preview = "preview.webp"
tags = ["nature", "mountains"]
```

### 4.2 `video`

`entry` is a video file, typically MP4 (H.264, H.265/HEVC) or WebM (VP9, AV1). Decoding uses
the operating system's decoders (Media Foundation on Windows), so the supported codecs depend
on the system. The video loops and is scaled according to the user's fit setting. Audio is
muted unless the user raises the volume.

```toml
spec = 1
id = "com.example.ocean-waves"
name = "Ocean Waves"
version = "1.2.0"
author = "Example Author"
license = "CC0-1.0"
type = "video"
entry = "waves.mp4"
preview = "preview.webp"
tags = ["nature", "water", "loop"]

[properties.speed]
type = "slider"
label = "Playback speed"
min = 0.25
max = 2.0
default = 1.0
step = 0.25
```

### 4.3 `shader`

`entry` is a WGSL source file containing fragment code. The engine draws it over the whole
monitor every frame (up to the frame rate limit), and stops when the wallpaper is paused or
hidden.

#### Convention

The engine **prepends** this prelude to the author's file:

```wgsl
struct Piko {
    resolution: vec2f, // output size in physical pixels
    mouse: vec2f,      // cursor position in pixels, origin top-left; (-1,-1) when unknown
    time: f32,         // seconds since the wallpaper started, pauses with playback
    delta: f32,        // seconds since the previous frame
    frame: u32,        // frame counter
    mouse_down: u32,   // 1 while the main button is held on the desktop, else 0
    clicks: array<vec4f, 8>,  // the last clicks on the desktop, newest first
    trail: array<vec4f, 32>,  // where the cursor has been lately, newest first
    audio: vec4f,             // loudness of the sound output: overall, bass, mids, treble
    spectrum: array<vec4f, 16>, // 64 frequency bands, four to a vector; see piko_band
}
@group(0) @binding(0) var<uniform> piko: Piko;

// Loudness of frequency band `index`, 0 (lowest) to 63 (highest).
fn piko_band(index: i32) -> f32
```

and **appends** the vertex stage and the fragment entry point. The author's file therefore:

- MUST define `fn piko_main(frag_coord: vec2f) -> vec4f`;
- MUST NOT declare resource bindings (`@group`/`@binding`) or entry points (`@vertex`,
  `@fragment`, `@compute`);
- MUST NOT declare the identifiers `Piko` or `piko`, nor any identifier starting with `piko_`
  other than `piko_main` (the engine reserves them);
- MAY declare any other constants, structs and helper functions.

`frag_coord` is the position of the pixel being shaded, in physical pixels with the origin at
the top-left corner of the monitor, sampled at the pixel centre (the top-left pixel is
`(0.5, 0.5)`). `piko.resolution` is the size of the same coordinate space.

`piko_main` returns the pixel colour as **sRGB-encoded** red, green and blue in `0.0..=1.0`
(the values are written to the display as they are, without conversion). Values outside that
range are clamped. The alpha component is ignored; wallpapers are always opaque.

`piko.time` is measured in seconds from the moment the wallpaper started and does not advance
while playback is paused, so animations resume where they stopped. A 32-bit float gets too
coarse for smooth motion after some hours, so an engine MAY start the clock again from `0` when
a wallpaper has played for long. The reference engine does so after 24 hours, or after one hour
when the wallpaper is put to rest while it is hidden.

#### Pointer

`piko.mouse` follows the cursor wherever it is, also over other windows and on other
monitors, in which case it lies outside `0..resolution`.

Every entry of `piko.clicks` and `piko.trail` holds a position in `xy`, in the same pixels as
`frag_coord`, and the value `piko.time` had at that moment in `z`, so `piko.time - entry.z` is
its age in seconds. `w` is reserved and `0`. Entries that were never filled have a `z` far in
the past (`-100000`); an effect that fades with age needs no special case for them.

- `piko.clicks` records presses of the main mouse button while the cursor is over the
  desktop, that is over the wallpaper or the icons. Clicks in other windows are not reported.
- `piko.trail` is the cursor position sampled about 30 times a second, so it covers roughly
  the last second. It keeps being sampled while the cursor rests.

Shaders keep no state between frames, so these two are what an effect that outlasts the
moment (a ripple, a wake, a spark) is built from.

#### Audio

A wallpaper that declares the `audio` permission is told how loud the computer's sound
output is. Every value is in `0.0..=1.0`, already smoothed for display: it follows a beat
almost at once and falls back over about half a second.

- `piko.audio` holds the overall loudness in `x`, and the loudness below 250 Hz, from 250 Hz
  to 2 kHz and above 2 kHz in `y`, `z` and `w`.
- `piko_band(i)` is the loudness of one of 64 bands that run from 40 Hz to 16 kHz in equal
  steps of pitch. An index outside `0..=63` is clamped.

The values come from the sound the computer plays, never from a microphone, and a wallpaper
gets nothing but these numbers. They are all `0.0` while nothing plays, when the engine has
no audio backend, and always for a wallpaper without the permission, so a shader SHOULD look
right in silence too.

#### Properties

When the manifest declares properties, the prelude also contains a second uniform,
`piko_props`, with one field per property, named after it:

| Property | Field type | Value |
|---|---|---|
| `slider` | `f32` | The number. |
| `bool` | `u32` | `1` when on, `0` when off. |
| `select` | `u32` | The zero-based index of the chosen option in `options`. |
| `color` | `vec3f` | sRGB-encoded red, green and blue in `0.0..=1.0`, ready to be returned from `piko_main`. |

`text` properties are not available to shaders, and neither are properties whose name does
not match `[a-z][a-z0-9_]*`. A wallpaper without usable properties has no `piko_props`.

For the manifest in the example below the engine adds:

```wgsl
struct piko_props_t {
    speed: f32,
}
@group(0) @binding(1) var<uniform> piko_props: piko_props_t;
```

Changing a value takes effect on the next frame, without restarting the wallpaper, so
`piko.time` keeps running. A shader that multiplies `piko.time` by a property will therefore
jump when the property changes; that is expected.

#### Compilation

The engine compiles the shader when the wallpaper is loaded. A shader that fails to compile
MUST NOT be displayed, and the engine SHOULD report the compiler error to the user.

GLSL sources (`.glsl`, `.frag`), including Shadertoy-style shaders with `iTime`,
`iResolution` and `iMouse`, are **reserved, not implemented yet**: the intended direction is to
translate them to WGSL with a compatible prelude.

#### Example

`wallpaper.toml`:

```toml
spec = 1
id = "com.example.plasma"
name = "Plasma"
version = "0.3.0"
author = "Example Author"
license = "MIT"
description = "Slow colour plasma that follows the mouse."
type = "shader"
entry = "plasma.wgsl"
preview = "preview.png"
tags = ["abstract", "colorful"]

[properties.speed]
type = "slider"
label = "Speed"
min = 0.1
max = 3.0
default = 1.0
```

`plasma.wgsl`:

```wgsl
const TAU: f32 = 6.28318530718;

fn palette(t: f32) -> vec3f {
    return 0.5 + 0.5 * cos(TAU * (vec3f(t) + vec3f(0.0, 0.33, 0.67)));
}

fn piko_main(frag_coord: vec2f) -> vec4f {
    let uv = frag_coord / piko.resolution;
    let aspect = piko.resolution.x / piko.resolution.y;
    var p = (uv - 0.5) * vec2f(aspect, 1.0);

    // Bend the field towards the cursor when the position is known.
    if piko.mouse.x >= 0.0 {
        let m = (piko.mouse / piko.resolution - 0.5) * vec2f(aspect, 1.0);
        p -= 0.15 * normalize(p - m + 1e-4) / (1.0 + 8.0 * length(p - m));
    }

    let t = piko.time * 0.2 * piko_props.speed;
    let v = sin(p.x * 6.0 + t) + sin(p.y * 7.0 - t) + sin(length(p) * 9.0 + t * 1.5);
    return vec4f(palette(v * 0.25 + t * 0.1), 1.0);
}
```

### 4.4 `web`

`entry` is an HTML file. The engine shows it over the whole monitor in the system webview
(WebView2 on Windows), in processes of its own.

#### Sandbox

- The page is served through a custom `piko://` scheme rooted at the wallpaper directory,
  never `file://`. Relative addresses and addresses starting with `/` name files of the
  wallpaper; nothing outside the directory is reachable.
- A Content Security Policy is sent with every file. Without the `network` permission the
  page can load from its own directory only (plus `data:` and `blob:`); with it, also over
  `https:` and `wss:`. Inline scripts and `eval` are allowed in both cases.
- The page cannot navigate to another address, open windows, download files, or be granted
  device permissions (camera, microphone, location and the like).
- The page receives no mouse or keyboard input: the desktop icons are in front of it.

#### The `piko` object

Before the page's own scripts run, the engine defines `window.piko`:

| Member | Meaning |
|---|---|
| `piko.properties` | The wallpaper's properties as an object: a `slider` is a number, a `bool` a boolean, a `color` a `#rrggbb` string, a `select` the chosen option and a `text` a string. |
| `piko.onProperties(fn)` | Calls `fn(properties)` right away and again whenever the user changes a property. |
| `piko.paused` | `true` while playback is paused. |
| `piko.onPause(fn)` | Calls `fn(paused)` right away and on every change. |
| `piko.onAudio(fn)` | With the `audio` permission: calls `fn({ level, bass, mid, treble, bands })` about 30 times a second, with the values described under "Audio" in 4.3; `bands` is an array of 64 numbers. Never called without the permission. |

While playback is paused the engine holds back `requestAnimationFrame` callbacks, pauses
`<video>` and `<audio>` elements and stops CSS animations, so the last picture stays on
screen. A page that animates with timers SHOULD stop them itself in `piko.onPause`.

For pages written for other engines, `window.wallpaperPropertyListener` is supported:
`applyUserProperties` is called with `{ name: { value } }` (colours as `"r g b"` with parts
in `0..1`) and `setPaused` with a boolean; `window.wallpaperRegisterAudioListener(fn)`
receives an array of 128 numbers, the 64 bands twice.

A page SHOULD work when `window.piko` is missing, so it can be opened in a browser while it
is being written.

Spec 1 engines that do not implement web wallpapers MUST still accept manifests of this
type (so they can be listed and installed), but MUST NOT pretend to display them.

### 4.5 `scene` (reserved, not implemented yet)

Scenes will be composed of layers (images, video, shaders), particle systems, parallax and
post-processing effects, rendered with the GPU. The scene description format will be
specified in a later revision; until then `entry` has no defined meaning for this type, and
the same acceptance rule as for `web` applies.

## 5. Complete minimal manifest

The smallest valid manifest:

```toml
spec = 1
id = "com.example.minimal"
name = "Minimal"
type = "image"
entry = "image.png"
```

## 6. Versioning

- `spec` is a positive integer. This document defines spec `1`.
- An engine supports every spec from `1` up to the highest version it knows. It MUST reject
  a manifest whose `spec` is `0` or greater than the highest version it supports, instead of
  guessing.
- Within a spec version, changes are **additive only**: new optional top-level keys, or new
  optional keys inside a property, that older engines can safely ignore. Defaults of existing
  keys do not change.
- Anything that an older engine would reject or misinterpret requires a new spec version.
  This includes new required keys, new `type` values, new property types, new permission
  values, stricter validation, and changes to the meaning of existing keys or to the shader
  convention.
- Authors SHOULD declare the lowest spec version that has every feature they use, so that
  the wallpaper works on as many engines as possible.
- Changes to this specification are proposed through an RFC issue in the project repository
  (see CONTRIBUTING.md). A machine-readable JSON Schema generated from the reference types is
  planned.
