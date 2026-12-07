//! Web wallpapers: an HTML page shown in the wallpaper window.
//!
//! The page runs in the system webview (WebView2 on Windows), in its own processes, and is
//! treated as untrusted:
//!
//! * it is served through the `piko://` scheme from the wallpaper's own directory, and
//!   nothing outside that directory can be read;
//! * every response carries a Content Security Policy that keeps it off the network unless
//!   the wallpaper holds the `network` permission;
//! * it cannot navigate away, open windows, download files, or ask for the camera, the
//!   microphone, the location or any other device permission;
//! * it has its own browser profile, separate from the user's browser and from the app.
//!
//! The engine talks to the page through a small script that is injected before the page's
//! own scripts (see [`bridge`]).

pub mod bridge;
pub mod serve;
#[cfg(windows)]
mod win;

use std::path::PathBuf;

#[cfg(windows)]
pub use win::WebWallpaper;

#[derive(Debug, thiserror::Error)]
pub enum WebError {
    #[error("the entry file `{0}` is not inside the wallpaper")]
    Entry(String),
    #[error("cannot start the webview (is the WebView2 runtime installed?): {0}")]
    Webview(String),
}

/// What a web wallpaper is opened with.
#[derive(Debug, Clone)]
pub struct WebOptions {
    /// The wallpaper's directory; the page can read this and nothing else.
    pub root: PathBuf,
    /// The page to show, relative to `root`.
    pub entry: String,
    /// Size of the wallpaper window in physical pixels.
    pub width: u32,
    pub height: u32,
    /// The wallpaper holds the `network` permission.
    pub network: bool,
    /// Where the webview keeps its profile.
    pub data_dir: PathBuf,
    /// The wallpaper's properties: an object of name to number, boolean or string.
    pub properties: serde_json::Value,
}
