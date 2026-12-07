# Piko Wallpaper desktop UI

Tauri 2 + Svelte 5 (runes) + TypeScript + Tailwind CSS 4. The UI is a thin client of the
daemon's IPC protocol (`crates/piko-ipc`); it owns no state of its own except the appearance
preference. It runs only while its window is open: closing the window exits the process, the
engine keeps running.

## Run

```sh
pnpm install

# Against the fake daemon (in-memory state, sample wallpapers in %TEMP%/piko-mock-daemon):
cargo run -p piko-ipc --example mock_daemon   # from the repository root
pnpm tauri dev                                # from apps/desktop

# UI only, in a browser, with a built-in mock (no Rust needed):
pnpm dev   # http://localhost:1420
           # ?daemon=stopped | ?daemon=missing | ?library=empty for edge states
```

`pnpm tauri dev` and `pnpm tauri build` first run `scripts/prepare-sidecars.mjs`, which builds
the engine and the CLI from the workspace and copies them to `src-tauri/binaries/` so they
ship next to the app.

If no daemon answers, the app starts `piko-daemon` itself, looking next to its own
executable, then at `PIKO_DAEMON_PATH`, then (debug builds) at `target/{debug,release}` of the
workspace.

## Check

```sh
pnpm check                              # svelte-check + TypeScript
pnpm build                              # production frontend
cd src-tauri && cargo clippy            # Rust side
pnpm tauri build                        # the installer (NSIS), with the engine and CLI inside
```

## Layout

| Path | What |
|---|---|
| `src-tauri/src/lib.rs` | Tauri commands, one per IPC request; asset scope; single instance |
| `src-tauri/src/daemon.rs` | Connection pool to the daemon, `ensure_daemon` (find and spawn) |
| `src/lib/types.ts` | Hand-written mirror of the protocol and core types |
| `src/lib/api.ts` | Typed command wrappers; dev-only browser mock fallback (`mock.ts`) |
| `src/lib/app.svelte.ts` | App state: connection, status polling, library, config saving |
| `src/lib/i18n.svelte.ts` | English and Polish dictionaries |
| `src-tauri/src/online/` | Discover: search and download from the online sources |
| `src/lib/discover.svelte.ts` | Discover state: queries, results, downloads |
| `src/lib/components/` | Views (Library, Discover, Settings) and widgets |

The icon is generated from `app-icon.svg` with `pnpm tauri icon app-icon.svg`.
