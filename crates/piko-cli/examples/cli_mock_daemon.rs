//! A stand-in daemon for trying `piko` without a desktop: it answers every request over the
//! real IPC transport, keeps state in memory and uses a real library under `PIKO_DATA_DIR`.
//!
//! ```text
//! set PIKO_DATA_DIR=%TEMP%\piko-mock      (or export PIKO_DATA_DIR=/tmp/piko-mock)
//! cargo run -p piko-cli --example cli_mock_daemon
//! cargo run -p piko-cli -- status
//! ```

use std::sync::Mutex;

use piko_core::{Config, Library, paths};
use piko_ipc::{MonitorStatus, PROTOCOL_VERSION, PlaybackState, Request, Response, Status};

struct State {
    paused: bool,
    config: Config,
    monitors: Vec<MonitorStatus>,
}

fn monitor(id: &str, x: i32, primary: bool) -> MonitorStatus {
    MonitorStatus {
        id: id.into(),
        name: format!("Mock {id}"),
        x,
        y: 0,
        width: 2560,
        height: 1440,
        refresh_hz: 144,
        scale: 1.0,
        primary,
        wallpaper: None,
        fit: Default::default(),
        state: PlaybackState::Idle,
        error: None,
    }
}

fn refresh_states(state: &mut State) {
    for m in &mut state.monitors {
        m.state = match (&m.wallpaper, state.paused) {
            (None, _) => PlaybackState::Idle,
            (Some(_), true) => PlaybackState::Paused,
            (Some(_), false) => PlaybackState::Running,
        };
    }
}

fn handle(state: &Mutex<State>, library: &Library, request: Request) -> Response {
    let mut state = state.lock().unwrap();
    let response = match request {
        Request::Status => Response::Status(Status {
            version: format!("{}-mock", env!("CARGO_PKG_VERSION")),
            protocol: PROTOCOL_VERSION,
            paused: state.paused,
            monitors: state.monitors.clone(),
        }),
        Request::ListWallpapers => Response::Wallpapers(library.scan()),
        Request::SetWallpaper { wallpaper, monitor } => {
            if library.get(&wallpaper).is_none() {
                return Response::error(format!("unknown wallpaper `{wallpaper}`"));
            }
            let mut found = false;
            for m in &mut state.monitors {
                if monitor.as_deref().is_none_or(|id| id == m.id) {
                    m.wallpaper = Some(wallpaper.clone());
                    found = true;
                }
            }
            if !found {
                return Response::error(format!("unknown monitor `{}`", monitor.unwrap()));
            }
            Response::Ok
        }
        Request::ClearWallpaper { monitor } => {
            for m in &mut state.monitors {
                if monitor.as_deref().is_none_or(|id| id == m.id) {
                    m.wallpaper = None;
                }
            }
            Response::Ok
        }
        Request::Import { path } => match library.import(&path) {
            Ok(entry) => Response::Wallpaper(Box::new(entry)),
            Err(err) => Response::error(format!("{err:#}")),
        },
        Request::ImportAs { path, meta, preview } => {
            match library.import_as(&path, meta, preview.as_deref()) {
                Ok(entry) => Response::Wallpaper(Box::new(entry)),
                Err(err) => Response::error(format!("{err:#}")),
            }
        }
        Request::Remove { wallpaper } => match library.remove(&wallpaper) {
            Ok(()) => Response::Ok,
            Err(err) => Response::error(err),
        },
        Request::SetProperty { wallpaper, name, value } => match library.get(&wallpaper) {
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
            state.config = *config;
            Response::Ok
        }
        Request::UpdateSettings { general, playback } => {
            state.config.general = general;
            state.config.playback = playback;
            Response::Ok
        }
        Request::SetFit { fit, monitor } => {
            for m in &mut state.monitors {
                if monitor.as_deref().is_none_or(|id| id == m.id) {
                    m.fit = fit;
                }
            }
            Response::Ok
        }
        Request::SetClock { clock } => {
            state.config.clock = clock;
            Response::Ok
        }
        Request::SetRotation { rotation } => {
            state.config.rotation = rotation.sanitized();
            Response::Ok
        }
        Request::NextWallpaper => {
            let available: Vec<String> =
                library.scan().iter().map(|entry| entry.id().to_owned()).collect();
            let current = state.monitors.iter().find_map(|m| m.wallpaper.clone());
            match state.config.rotation.next(current.as_deref(), &available, 0) {
                Some(next) => {
                    for m in &mut state.monitors {
                        m.wallpaper = Some(next.clone());
                    }
                    Response::Ok
                }
                None => Response::error("there is no other wallpaper to switch to"),
            }
        }
        Request::Shutdown => {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                std::process::exit(0);
            });
            Response::Ok
        }
    };
    refresh_states(&mut state);
    response
}

fn main() -> anyhow::Result<()> {
    let library = Library::new(paths::wallpapers_dir());
    eprintln!("mock daemon: library at {}", library.root().display());
    let state = Mutex::new(State {
        paused: false,
        config: Config::load(&paths::config_file())?,
        monitors: vec![monitor("mock-1", 0, true), monitor("mock-2", 2560, false)],
    });
    piko_ipc::serve(move |request| handle(&state, &library, request))
}
