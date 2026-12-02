//! Connection to the Piko Wallpaper daemon, and starting it when it is not running.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use piko_ipc::{Client, Request, Response};

/// Idle connections kept for reuse. More than one so a slow request (an import copying a
/// large video) does not block the status polling of the UI.
const MAX_IDLE: usize = 4;
const START_TIMEOUT: Duration = Duration::from_secs(6);

#[derive(Default)]
pub struct Daemon {
    idle: Mutex<Vec<Client>>,
    /// Held while spawning the daemon so concurrent callers do not start it twice.
    starting: Mutex<()>,
}

impl Daemon {
    /// Sends a request. A [`Response::Error`] becomes `Err(message)`. A stale pooled
    /// connection (daemon restarted) is replaced by a fresh one and the request retried once.
    pub fn call(&self, request: Request) -> Result<Response, String> {
        let pooled = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let (mut client, reused) = match pooled {
            Some(client) => (client, true),
            None => (connect()?, false),
        };
        let response = match client.request(&request) {
            Ok(response) => response,
            Err(_) if reused => {
                client = connect()?;
                client.request(&request).map_err(|e| format!("{e:#}"))?
            }
            Err(err) => return Err(format!("{err:#}")),
        };
        {
            let mut idle = self.idle.lock().unwrap_or_else(|e| e.into_inner());
            if idle.len() < MAX_IDLE {
                idle.push(client);
            }
        }
        match response {
            Response::Error { message } => Err(message),
            response => Ok(response),
        }
    }

    /// Makes sure a daemon is listening, spawning it if needed. Returns `true` when this
    /// call started it.
    pub fn ensure_running(&self) -> Result<bool, String> {
        if Client::connect().is_ok() {
            return Ok(false);
        }
        let _guard = self.starting.lock().unwrap_or_else(|e| e.into_inner());
        // Another caller may have started it while we waited for the lock.
        if Client::connect().is_ok() {
            return Ok(false);
        }
        self.idle.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let exe = find_daemon().ok_or_else(|| {
            "cannot find piko-daemon; install it next to the app or set PIKO_DAEMON_PATH".to_owned()
        })?;
        spawn_detached(&exe).map_err(|e| format!("cannot start {}: {e}", exe.display()))?;

        let deadline = Instant::now() + START_TIMEOUT;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(150));
            if Client::connect().is_ok() {
                return Ok(true);
            }
        }
        Err("the engine was started but does not respond".to_owned())
    }
}

fn connect() -> Result<Client, String> {
    Client::connect().map_err(|e| format!("{e:#}"))
}

const DAEMON_EXE: &str = if cfg!(windows) { "piko-daemon.exe" } else { "piko-daemon" };

/// Next to the current executable, then `PIKO_DAEMON_PATH`, then (debug builds only) the
/// workspace `target/` directory.
fn find_daemon() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from))
    {
        candidates.push(dir.join(DAEMON_EXE));
    }
    if let Some(path) = std::env::var_os("PIKO_DAEMON_PATH") {
        candidates.push(PathBuf::from(path));
    }
    if cfg!(debug_assertions) {
        // apps/desktop/src-tauri -> repository root
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        for profile in ["debug", "release"] {
            candidates.push(root.join("target").join(profile).join(DAEMON_EXE));
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn spawn_detached(exe: &Path) -> std::io::Result<()> {
    let mut command = Command::new(exe);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    // The child is intentionally not waited for: the daemon outlives the UI.
    command.spawn().map(drop)
}
