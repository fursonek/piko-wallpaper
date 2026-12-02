//! Well-known locations on disk.

use std::path::PathBuf;

use directories::ProjectDirs;

/// Name of the local socket / named pipe the daemon listens on.
pub const IPC_SOCKET_NAME: &str = "piko-wallpaper.sock";

fn dirs() -> ProjectDirs {
    ProjectDirs::from("dev", "piko", "PikoWallpaper").expect("no home directory available")
}

/// Root of all user data. Overridable with `PIKO_DATA_DIR` (used by tests and portable installs).
pub fn data_dir() -> PathBuf {
    match std::env::var_os("PIKO_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs().data_dir().to_path_buf(),
    }
}

pub fn config_file() -> PathBuf {
    data_dir().join("config.toml")
}

pub fn wallpapers_dir() -> PathBuf {
    data_dir().join("wallpapers")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}
