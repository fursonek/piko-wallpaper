//! A fake daemon for developing IPC clients (the desktop UI, the CLI) without the real engine.
//!
//! It serves the real protocol on the real socket, keeps playback state and configuration in
//! memory, and keeps a real [`Library`] in a temporary directory (`%TEMP%/piko-mock-daemon`,
//! or `PIKO_MOCK_DIR`) seeded with a few sample wallpapers, so import and remove really work.
//!
//! ```text
//! cargo run -p piko-ipc --example mock_daemon
//! ```

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use piko_core::config::{ALL_MONITORS, MonitorConfig};
use piko_core::manifest::{MANIFEST_FILE, SPEC_VERSION};
use piko_core::{Config, Library, Manifest, WallpaperKind};
use piko_ipc::{MonitorStatus, PROTOCOL_VERSION, PlaybackState, Request, Response, Status};

struct FakeMonitor {
    id: &'static str,
    name: &'static str,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    refresh_hz: u32,
    scale: f32,
    primary: bool,
}

const MONITORS: &[FakeMonitor] = &[
    FakeMonitor {
        id: "mock-display-1",
        name: "DELL U2723QE",
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        refresh_hz: 60,
        scale: 1.5,
        primary: true,
    },
    FakeMonitor {
        id: "mock-display-2",
        name: "LG 24GN600",
        x: 2560,
        y: 180,
        width: 1920,
        height: 1080,
        refresh_hz: 144,
        scale: 1.0,
        primary: false,
    },
];

struct State {
    library: Library,
    config: Config,
    paused: bool,
}

fn main() -> anyhow::Result<()> {
    let root = std::env::var_os("PIKO_MOCK_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("piko-mock-daemon"));
    let library = Library::new(root.join("wallpapers"));
    seed(&library)?;
    println!("mock daemon: library at {}", library.root().display());
    println!("mock daemon: listening on `{}`", piko_core::paths::IPC_SOCKET_NAME);

    let state = Mutex::new(State { library, config: Config::default(), paused: false });
    piko_ipc::serve(move |request| {
        println!("<- {request:?}");
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(request, Request::Shutdown) {
            println!("mock daemon: shutting down");
            std::process::exit(0);
        }
        handle(&mut state, request)
    })
}

fn handle(state: &mut State, request: Request) -> Response {
    match request {
        Request::Status => Response::Status(status(state)),
        Request::ListWallpapers => Response::Wallpapers(state.library.scan()),
        Request::SetWallpaper { wallpaper, monitor } => {
            if state.library.get(&wallpaper).is_none() {
                return Response::error(format!("unknown wallpaper `{wallpaper}`"));
            }
            match monitor {
                Some(id) => {
                    if !MONITORS.iter().any(|m| m.id == id) {
                        return Response::error(format!("unknown monitor `{id}`"));
                    }
                    state.config.monitors.entry(id).or_default().wallpaper = Some(wallpaper);
                }
                None => {
                    state.config.monitors.clear();
                    state.config.monitors.insert(
                        ALL_MONITORS.into(),
                        MonitorConfig { wallpaper: Some(wallpaper), ..Default::default() },
                    );
                }
            }
            Response::Ok
        }
        Request::ClearWallpaper { monitor } => {
            match monitor {
                Some(id) => {
                    state.config.monitors.entry(id).or_default().wallpaper = None;
                }
                None => state.config.monitors.clear(),
            }
            Response::Ok
        }
        Request::Import { path } => match state.library.import(&path) {
            Ok(entry) => Response::Wallpaper(Box::new(entry)),
            Err(err) => Response::error(format!("{err:#}")),
        },
        Request::ImportAs { path, meta, preview } => {
            match state.library.import_as(&path, meta, preview.as_deref()) {
                Ok(entry) => Response::Wallpaper(Box::new(entry)),
                Err(err) => Response::error(format!("{err:#}")),
            }
        }
        Request::Remove { wallpaper } => {
            for monitor in state.config.monitors.values_mut() {
                if monitor.wallpaper.as_deref() == Some(wallpaper.as_str()) {
                    monitor.wallpaper = None;
                }
            }
            match state.library.remove(&wallpaper) {
                Ok(()) => Response::Ok,
                Err(err) => Response::error(format!("{err:#}")),
            }
        }
        Request::SetProperty { wallpaper, name, value } => match state.library.get(&wallpaper) {
            Some(entry) => {
                match state.config.set_property(&entry.manifest, &name, value.as_ref()) {
                    Ok(()) => Response::Ok,
                    Err(err) => Response::error(err),
                }
            }
            None => Response::error(format!("unknown wallpaper `{wallpaper}`")),
        },
        Request::ResetProperties { wallpaper } => {
            state.config.properties.remove(&wallpaper);
            Response::Ok
        }
        Request::Pause => {
            state.paused = true;
            Response::Ok
        }
        Request::Resume => {
            state.paused = false;
            Response::Ok
        }
        Request::GetConfig => Response::Config(Box::new(state.config.clone())),
        Request::SetConfig { config } => {
            if config.playback.volume.is_nan() || !(0.0..=1.0).contains(&config.playback.volume) {
                return Response::error("volume must be between 0 and 1");
            }
            state.config = *config;
            Response::Ok
        }
        Request::UpdateSettings { general, playback } => {
            if playback.volume.is_nan() || !(0.0..=1.0).contains(&playback.volume) {
                return Response::error("volume must be between 0 and 1");
            }
            state.config.general = general;
            state.config.playback = playback;
            Response::Ok
        }
        Request::SetFit { fit, monitor } => {
            match monitor {
                Some(id) => state.config.monitors.entry(id).or_default().fit = fit,
                None => {
                    for settings in state.config.monitors.values_mut() {
                        settings.fit = fit;
                    }
                    state.config.monitors.entry(ALL_MONITORS.into()).or_default().fit = fit;
                }
            }
            Response::Ok
        }
        Request::SetClock { clock } => {
            state.config.clock = clock.sanitized();
            Response::Ok
        }
        Request::SetRotation { rotation } => {
            state.config.rotation = rotation.sanitized();
            Response::Ok
        }
        Request::NextWallpaper => Response::Ok,
        Request::Shutdown => Response::Ok,
    }
}

fn fit_of(state: &State, monitor: &str) -> piko_core::FitMode {
    state.config.monitor(monitor).fit
}

fn status(state: &State) -> Status {
    let state_ref = state;
    let monitors = MONITORS
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let wallpaper =
                state.config.monitor(m.id).wallpaper.filter(|id| state.library.get(id).is_some());
            let state = match (&wallpaper, state.paused) {
                (None, _) => PlaybackState::Idle,
                (Some(_), true) => PlaybackState::Paused,
                // Pretend a maximized window covers the secondary monitor.
                (Some(_), false) if i == 1 => PlaybackState::Throttled,
                (Some(_), false) => PlaybackState::Running,
            };
            MonitorStatus {
                id: m.id.into(),
                name: m.name.into(),
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
                refresh_hz: m.refresh_hz,
                scale: m.scale,
                primary: m.primary,
                wallpaper,
                fit: fit_of(state_ref, m.id),
                state,
                error: None,
            }
        })
        .collect();
    Status {
        version: format!("{} (mock)", env!("CARGO_PKG_VERSION")),
        protocol: PROTOCOL_VERSION,
        paused: state.paused,
        monitors,
    }
}

/// `(id, name, kind, entry, preview, tags, description)`
type Sample<'a> =
    (&'a str, &'a str, WallpaperKind, &'a str, Option<&'a str>, &'a [&'a str], Option<&'a str>);

/// Writes sample wallpapers into an empty library.
fn seed(library: &Library) -> anyhow::Result<()> {
    if !library.scan().is_empty() {
        return Ok(());
    }
    let samples: &[Sample] = &[
        (
            "dev.piko.aurora",
            "Aurora",
            WallpaperKind::Image,
            "aurora.svg",
            Some("aurora.svg"),
            &["calm", "night"],
            Some("Soft northern lights over a still horizon."),
        ),
        (
            "dev.piko.dunes",
            "Dunes at Dusk",
            WallpaperKind::Image,
            "dunes.svg",
            Some("dunes.svg"),
            &["landscape", "warm"],
            Some("Layered sand dunes in the last light of the day."),
        ),
        (
            "dev.piko.plasma",
            "Plasma Flow",
            WallpaperKind::Shader,
            "main.wgsl",
            None,
            &["abstract", "colorful"],
            Some("A classic plasma effect with slowly drifting colours."),
        ),
        (
            "dev.piko.clock",
            "Minimal Clock",
            WallpaperKind::Web,
            "index.html",
            None,
            &["clock", "minimal"],
            None,
        ),
        (
            "dev.piko.ocean",
            "Ocean Loop",
            WallpaperKind::Video,
            "ocean.mp4",
            None,
            &["nature"],
            Some("Placeholder video entry (not a real video file)."),
        ),
    ];
    for (id, name, kind, entry, preview, tags, description) in samples {
        let dir = library.root().join(id);
        std::fs::create_dir_all(&dir)?;
        let content = match *entry {
            "aurora.svg" => svg("#0b1026", "#1f6f78", "#7ee8a2"),
            "dunes.svg" => svg("#2b1638", "#c8553d", "#f6c28b"),
            "main.wgsl" => "// plasma\n".to_owned(),
            "index.html" => "<!doctype html><title>clock</title>".to_owned(),
            _ => String::new(),
        };
        std::fs::write(dir.join(entry), content)?;
        let manifest = Manifest {
            spec: SPEC_VERSION,
            id: (*id).into(),
            name: (*name).into(),
            version: "1.0.0".into(),
            author: Some("Piko Wallpaper".into()),
            license: Some("CC0-1.0".into()),
            description: description.map(Into::into),
            kind: *kind,
            entry: (*entry).into(),
            preview: preview.map(Into::into),
            tags: tags.iter().map(|t| (*t).into()).collect(),
            permissions: Vec::new(),
            properties: Default::default(),
        };
        write_manifest(&dir, &manifest)?;
    }
    Ok(())
}

fn write_manifest(dir: &Path, manifest: &Manifest) -> anyhow::Result<()> {
    manifest.validate()?;
    std::fs::write(dir.join(MANIFEST_FILE), manifest.to_toml())?;
    Ok(())
}

fn svg(top: &str, middle: &str, glow: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 900" width="1600" height="900">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{middle}"/></linearGradient>
<radialGradient id="r" cx="0.7" cy="0.35" r="0.6"><stop offset="0" stop-color="{glow}" stop-opacity="0.7"/><stop offset="1" stop-color="{glow}" stop-opacity="0"/></radialGradient>
</defs>
<rect width="1600" height="900" fill="url(#g)"/>
<rect width="1600" height="900" fill="url(#r)"/>
<path d="M0 700 Q 400 560 800 690 T 1600 640 V 900 H 0 Z" fill="{top}" opacity="0.65"/>
<path d="M0 780 Q 500 690 900 780 T 1600 760 V 900 H 0 Z" fill="{top}" opacity="0.9"/>
</svg>"#
    )
}
