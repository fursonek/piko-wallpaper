//! The WebView2 backend, through `wry`.

use std::borrow::Cow;

use raw_window_handle::HasWindowHandle;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::http::{Request, Response, StatusCode, header};
use wry::{
    BackgroundThrottlingPolicy, NewWindowResponse, PermissionResponse, Rect, WebContext, WebView,
    WebViewBuilder, WebViewBuilderExtWindows,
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
        let entry = options.entry.replace('\\', "/");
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
            .with_url(format!("piko://{HOST}/{entry}"))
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
    let Ok(bytes) = std::fs::read(&file) else {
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
    let len = bytes.len() as u64;
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serve::byte_range(value, len));
    let built = match range {
        Some((first, last)) => response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {first}-{last}/{len}"))
            .body(Cow::Owned(bytes[first as usize..=last as usize].to_vec())),
        None => response.status(StatusCode::OK).body(Cow::Owned(bytes)),
    };
    built.unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}
