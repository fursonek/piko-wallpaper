//! Locating and starting `piko-daemon` for `piko start`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use crate::app::{Connector, NotRunning};

/// Environment variable that points at a specific daemon executable.
pub const DAEMON_PATH_ENV: &str = "PIKO_DAEMON_PATH";

/// How long to wait for a freshly started daemon to open its IPC socket.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);

/// Finds the daemon executable. `PIKO_DAEMON_PATH` wins when set, because an explicit
/// override should never be shadowed; otherwise the daemon must sit next to `piko`.
pub fn find_daemon(
    env_override: Option<PathBuf>,
    current_exe: Option<&Path>,
) -> anyhow::Result<PathBuf> {
    if let Some(path) = env_override.filter(|p| !p.as_os_str().is_empty()) {
        if path.is_file() {
            return Ok(path);
        }
        bail!("{DAEMON_PATH_ENV} points to {}, which is not a file", path.display());
    }
    let name = format!("piko-daemon{}", std::env::consts::EXE_SUFFIX);
    let sibling = current_exe.and_then(Path::parent).map(|dir| dir.join(&name));
    match sibling {
        Some(path) if path.is_file() => Ok(path),
        Some(path) => bail!(
            "cannot find the daemon: {} does not exist (set {DAEMON_PATH_ENV} to its location)",
            path.display()
        ),
        None => bail!("cannot find the daemon (set {DAEMON_PATH_ENV} to its location)"),
    }
}

/// Starts the daemon detached from this console and waits until it accepts connections.
/// Returns its process id.
pub fn launch(connector: &mut Connector) -> anyhow::Result<u32> {
    let exe = find_daemon(
        std::env::var_os(DAEMON_PATH_ENV).map(PathBuf::from),
        std::env::current_exe().ok().as_deref(),
    )?;

    let mut command = Command::new(&exe);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut command);
    let mut child = command.spawn().with_context(|| format!("cannot start {}", exe.display()))?;
    let pid = child.id();

    let deadline = Instant::now() + STARTUP_TIMEOUT;
    loop {
        match connector() {
            Ok(_) => return Ok(pid),
            Err(err) if !err.is::<NotRunning>() => return Err(err),
            Err(_) => {}
        }
        if let Some(status) = child.try_wait()? {
            bail!("{} exited during startup ({status}); see its log for details", exe.display());
        }
        if Instant::now() >= deadline {
            bail!(
                "{} started (pid {pid}) but did not respond within {}s",
                exe.display(),
                STARTUP_TIMEOUT.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // Own process group, so Ctrl+C in this terminal does not reach the daemon.
    command.process_group(0);
}

#[cfg(not(any(windows, unix)))]
fn detach(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_override_wins_and_must_exist() {
        let this = std::env::current_exe().unwrap();
        assert_eq!(find_daemon(Some(this.clone()), None).unwrap(), this);
        let err = find_daemon(Some("C:/nope/piko-daemon.exe".into()), Some(&this)).unwrap_err();
        assert!(err.to_string().contains(DAEMON_PATH_ENV));
    }

    #[test]
    fn falls_back_to_sibling_of_current_exe() {
        let dir = std::env::temp_dir().join(format!("piko-cli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let daemon = dir.join(format!("piko-daemon{}", std::env::consts::EXE_SUFFIX));
        let piko = dir.join("piko");
        assert!(find_daemon(None, Some(&piko)).is_err());
        std::fs::write(&daemon, b"").unwrap();
        assert_eq!(find_daemon(Some(PathBuf::new()), Some(&piko)).unwrap(), daemon);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
