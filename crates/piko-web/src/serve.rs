//! Serving a wallpaper's files to its page, and nothing else.

use std::path::{Component, Path, PathBuf};

/// The host part of every address the page lives at: `piko://wallpaper/...`.
pub const HOST: &str = "wallpaper";

/// The Content Security Policy sent with every response. Without the `network` permission
/// the page can only load from its own directory; with it, also over HTTPS.
pub fn content_security_policy(network: bool) -> String {
    // Inline scripts and eval stay allowed: the page is confined as a whole, and web
    // wallpapers written for other engines rely on both.
    let local = "'self' data: blob: 'unsafe-inline' 'unsafe-eval'";
    let (remote, sockets) = if network { (" https:", " https: wss:") } else { ("", "") };
    format!(
        "default-src {local}{remote}; connect-src 'self' data: blob:{sockets}; \
         form-action 'none'; base-uri 'self'; object-src 'none'"
    )
}

/// The file a request path names, or `None` when it is not a file inside `root`.
pub fn resolve(root: &Path, request_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(request_path)?;
    let relative = decoded.trim_start_matches('/');
    if relative.is_empty() || relative.contains(['\\', ':', '\0']) {
        return None;
    }
    let relative = Path::new(relative);
    if !relative.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    // Compare real paths, so a link inside the wallpaper cannot point out of it.
    let root = root.canonicalize().ok()?;
    let file = root.join(relative).canonicalize().ok()?;
    (file.starts_with(&root) && file.is_file()).then_some(file)
}

/// The path of `entry`, a file named relative to the wallpaper, as it stands in an address.
pub fn url_path(entry: &str) -> String {
    let mut path = String::new();
    for part in entry.split(['/', '\\']).filter(|part| !matches!(*part, "" | ".")) {
        path.push('/');
        for byte in part.bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    path.push(char::from(byte));
                }
                _ => path.push_str(&format!("%{byte:02X}")),
            }
        }
    }
    path
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The most that is sent for a range without an end. A media element asks for "everything from
/// here" whenever it starts or seeks, and comes back for the rest once it needs it.
const OPEN_RANGE: u64 = 4 << 20;

/// The part of a file of `len` bytes to answer a `Range` header with, as first and last byte.
/// Only a single range is understood; anything else means the whole file.
pub fn byte_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (first, last) = spec.split_once('-')?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (first, last) = match (first.trim(), last.trim()) {
        // The last N bytes.
        ("", suffix) => (len.saturating_sub(suffix.parse().ok()?), len - 1),
        (first, "") => {
            let first: u64 = first.parse().ok()?;
            (first, first.saturating_add(OPEN_RANGE - 1).min(len - 1))
        }
        (first, last) => (first.parse().ok()?, last.parse::<u64>().ok()?.min(len - 1)),
    };
    (first <= last && first < len).then_some((first, last))
}

/// The media type of a file, by its extension.
pub fn mime_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "glsl" | "vert" | "frag" | "wgsl" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wallpaper() -> PathBuf {
        let root = std::env::temp_dir().join(format!("piko-web-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("wall/js")).unwrap();
        std::fs::write(root.join("wall/index.html"), "<p>hi</p>").unwrap();
        std::fs::write(root.join("wall/js/my app.js"), "1").unwrap();
        std::fs::write(root.join("secret.txt"), "no").unwrap();
        root
    }

    #[test]
    fn only_files_inside_the_wallpaper_are_served() {
        let base = wallpaper();
        let root = base.join("wall");
        assert!(resolve(&root, "/index.html").is_some());
        assert!(resolve(&root, "/js/my%20app.js").is_some());
        for path in [
            "/../secret.txt",
            "/js/../../secret.txt",
            "/%2e%2e/secret.txt",
            "/..%5csecret.txt",
            "/C:/Windows/win.ini",
            "//server/share/file",
            "/js",
            "/",
            "",
            "/missing.html",
            "/%zz",
        ] {
            assert_eq!(resolve(&root, path), None, "{path}");
        }
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn entry_files_are_found_by_their_address() {
        assert_eq!(url_path("index.html"), "/index.html");
        assert_eq!(url_path("./dist\\index.html"), "/dist/index.html");
        assert_eq!(
            url_path("100% zażółć #1.html"),
            "/100%25%20za%C5%BC%C3%B3%C5%82%C4%87%20%231.html"
        );

        let root = std::env::temp_dir().join(format!("piko-web-entry-{}", std::process::id()));
        std::fs::create_dir_all(root.join("dist")).unwrap();
        for name in ["100% #1.html", "dist/index.html"] {
            std::fs::write(root.join(name), "").unwrap();
            assert!(resolve(&root, &url_path(name)).is_some(), "{name}");
        }
        assert_eq!(resolve(&root, &url_path("../secret.txt")), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_policy_opens_the_network_only_on_request() {
        let closed = content_security_policy(false);
        assert!(!closed.contains("https:") && !closed.contains("wss:"));
        assert!(closed.contains("connect-src 'self' data: blob:;"));
        let open = content_security_policy(true);
        assert!(
            open.contains("default-src 'self' data: blob: 'unsafe-inline' 'unsafe-eval' https:;")
        );
        assert!(open.contains("wss:"));
    }

    #[test]
    fn ranges_are_read_carefully() {
        assert_eq!(byte_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(byte_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(byte_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(byte_range("bytes=0-5000", 1000), Some((0, 999)));
        for bad in ["bytes=5-2", "bytes=1000-", "bytes=0-1,5-6", "items=0-1", "bytes=a-b"] {
            assert_eq!(byte_range(bad, 1000), None, "{bad}");
        }
        assert_eq!(byte_range("bytes=0-", 0), None);
        // A large file is handed out in parts.
        let len = 3 * OPEN_RANGE;
        assert_eq!(byte_range("bytes=0-", len), Some((0, OPEN_RANGE - 1)));
        assert_eq!(byte_range("bytes=100-", len), Some((100, OPEN_RANGE + 99)));
        assert_eq!(byte_range(&format!("bytes={}-", len - 1), len), Some((len - 1, len - 1)));
        assert_eq!(byte_range("bytes=18446744073709551615-", len), None);
    }

    #[test]
    fn media_types_follow_the_extension() {
        assert_eq!(mime_type(Path::new("a/INDEX.HTML")), "text/html; charset=utf-8");
        assert_eq!(mime_type(Path::new("x.woff2")), "font/woff2");
        assert_eq!(mime_type(Path::new("noext")), "application/octet-stream");
    }
}
