# ADR 0001: Architecture

- Status: accepted
- Date: 2026-12-02

## Context

A live wallpaper engine runs for as long as the user is logged in. Its idle cost (memory, CPU,
GPU, battery) matters more than almost anything else, while the settings UI is used for a few
minutes at a time. The engine has to integrate with the desktop of three operating systems,
decode video efficiently and render shaders, and it should be easy for contributors to work on
the user-facing parts.

## Decision

1. **Daemon plus on-demand clients.** `piko-daemon` is the only process that runs all the
   time. It owns the wallpaper windows (one per monitor), the playback rules and the library.
   The desktop UI and the `piko` CLI are separate processes and equal clients of the same local
   IPC protocol (newline-delimited JSON over a named pipe or Unix domain socket, versioned with
   `PROTOCOL_VERSION`). Anything the UI can do, the CLI can do.
2. **Rust for the engine.** Predictable frame times without a garbage collector, low memory,
   and direct access to OS and GPU APIs (`windows-rs`, `wgpu`).
3. **`wgpu` for rendering** (DX12, Vulkan, Metal from one code base, WGSL shaders). Bevy, raw
   Direct3D and OpenGL were rejected as too heavy, Windows-only, or deprecated respectively.
4. **Per-type render paths.** Every wallpaper type uses the cheapest path that works:
   images render once and then idle (0 FPS); video uses the OS hardware decoder (Media
   Foundation on Windows) and does not go through `wgpu`; shaders and, later, scenes use
   `wgpu`; web wallpapers (later) use the system webview in its own process.
5. **Tauri 2 + Svelte 5 + TypeScript for the UI.** The UI is a media gallery, which the web
   platform does best, and it is a large pool of potential contributors. Its webview memory
   cost only applies while the window is open, because the UI is not the engine.
6. **The render loop runs on its own thread**, paced by events and the monitor's refresh rate,
   not by the async runtime used for IPC.
7. **Platform code behind traits** (`DesktopHost`, `VideoBackend`) so that Linux and macOS
   can be added without touching the rest of the engine.

## Consequences

- Idle cost is bounded by the daemon alone; the UI can be heavier without hurting it.
- The IPC protocol is a public contract: changes go through an RFC and a version bump.
- Two toolchains (Cargo and pnpm) and two Cargo projects (workspace and `src-tauri`).
- The Windows desktop integration relies on undocumented behaviour (`Progman`/`WorkerW`) and
  needs a compatibility layer per Windows build, plus recovery when Explorer restarts.
- Effects on top of video require sharing textures between the video decoder and `wgpu`,
  which is deferred to a later phase.
