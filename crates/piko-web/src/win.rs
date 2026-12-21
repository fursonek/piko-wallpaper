//! The WebView2 backend, through `wry`.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use raw_window_handle::HasWindowHandle;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::http::{Request, Response, StatusCode, header};
use wry::{
    BackgroundThrottlingPolicy, MemoryUsageLevel, NewWindowResponse, PermissionResponse, Rect,
    WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::serve::{self, HOST};
use crate::{WebError, WebOptions, bridge};

/// A web wallpaper running in a window. Dropping it closes the webview.
pub struct WebWallpaper {
    view: WebView,
    /// Kept alive for the webview, which borrows its profile directory.
    _context: WebContext,
}

impl WebWallpaper {
    /// Opens the page inside `window`. Must be called on the thread that owns the window and
    /// pumps its messages.
    pub fn open(window: &impl HasWindowHandle, options: WebOptions) -> Result<Self, WebError> {
        let entry = serve::url_path(&options.entry);
        if serve::resolve(&options.root, &entry).is_none() {
            return Err(WebError::Entry(options.entry));
        }
        let mut context = WebContext::new(Some(options.data_dir.clone()));
        let root = options.root.clone();
        let policy = serve::content_security_policy(options.network);
        let origin = format!("http://piko.{HOST}/");

        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_custom_protocol("piko".into(), move |_id, request| {
                respond(&root, &policy, &request)
            })
            .with_url(format!("piko://{HOST}{entry}"))
            .with_initialization_script(bridge::script(&options.properties))
            // The page stays where it is: no other site, no new windows, no downloads.
            .with_navigation_handler(move |url| url.starts_with(&origin) || url == "about:blank")
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_bounds(Rect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(options.width, options.height).into(),
            })
            .with_background_color((0, 0, 0, 255))
            .with_autoplay(true)
            .with_focused(false)
            .with_clipboard(false)
            .with_devtools(false)
            .with_hotkeys_zoom(false)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            // The window sits behind the desktop icons and never counts as "in front".
            .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
            .build_as_child(window)
            .map_err(|err| WebError::Webview(err.to_string()))?;
        Ok(Self { view, _context: context })
    }

    fn run(&self, script: &str) {
        if let Err(err) = self.view.evaluate_script(script) {
            tracing::debug!("web wallpaper: {err}");
        }
    }

    /// Pauses or resumes the page. Paused, it keeps its last picture.
    pub fn set_playing(&self, playing: bool) {
        self.run(&bridge::set_paused(!playing));
    }

    /// Tells the webview that the page will stay paused for a while (or no longer), so it can
    /// give back memory it does not need for that.
    pub fn set_resting(&self, resting: bool) {
        let level = if resting { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal };
        if let Err(err) = self.view.set_memory_usage_level(level) {
            tracing::debug!("web wallpaper: {err}");
        }
    }

    /// Hands new property values to the page.
    pub fn set_properties(&self, properties: &serde_json::Value) {
        self.run(&bridge::set_properties(properties));
    }

    /// Hands the page one moment of the sound output.
    pub fn set_audio(&self, levels: [f32; 4], bands: &[f32]) {
        self.run(&bridge::set_audio(levels, bands));
    }
}

fn respond(
    root: &std::path::Path,
    policy: &str,
    request: &Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let plain = |status: StatusCode| {
        Response::builder()
            .status(status)
            .header(header::CONTENT_SECURITY_POLICY, policy)
            .body(Cow::Borrowed(&[][..]))
            .expect("a response without a body is valid")
    };
    if request.method() != wry::http::Method::GET {
        return plain(StatusCode::METHOD_NOT_ALLOWED);
    }
    let Some(file) = serve::resolve(root, request.uri().path()) else {
        return plain(StatusCode::NOT_FOUND);
    };
    let Ok((mut source, len)) = File::open(&file).and_then(|f| f.metadata().map(|m| (f, m.len())))
    else {
        return plain(StatusCode::NOT_FOUND);
    };
    let response = Response::builder()
        .header(header::CONTENT_TYPE, serve::mime_type(&file))
        .header(header::CONTENT_SECURITY_POLICY, policy)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCEPT_RANGES, "bytes");
    // Media elements ask for parts of a file; without an answer to that they cannot seek,
    // and so cannot loop.
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serve::byte_range(value, len));
    let (response, start, count) = match range {
        Some((first, last)) => (
            response
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {first}-{last}/{len}")),
            first,
            last - first + 1,
        ),
        None => (response.status(StatusCode::OK), 0, len),
    };
    let Ok(bytes) = read_part(&mut source, start, count) else {
        return plain(StatusCode::INTERNAL_SERVER_ERROR);
    };
    response.body(Cow::Owned(bytes)).unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}

/// `count` bytes of `file` from `start` on.
fn read_part(file: &mut File, start: u64, count: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![0; usize::try_from(count).map_err(io::Error::other)?];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}
