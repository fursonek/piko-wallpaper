//! The HTTP client the online sources share.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, ResponseExt};

/// Largest file a download may be: generous for a 4K loop, small enough to stop a runaway.
const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024 * 1024;

pub struct Http {
    agent: Agent,
}

impl Default for Http {
    fn default() -> Self {
        let config = Agent::config_builder()
            .user_agent(concat!("PikoWallpaper/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // The system's TLS stack and its certificate store, as a browser would use.
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build();
        Self { agent: config.new_agent() }
    }
}

fn describe(err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(401 | 403) => {
            "the server refused the request (is the API key right?)".into()
        }
        ureq::Error::StatusCode(429) => "too many requests; try again in a moment".into(),
        ureq::Error::StatusCode(code) => format!("the server answered with an error ({code})"),
        other => format!("cannot reach the server: {other}"),
    }
}

impl Http {
    /// Fetches a page as text. Returns the text and the URL it was finally served from.
    pub fn text(&self, url: &str) -> Result<(String, String), String> {
        let mut response = self.agent.get(url).call().map_err(describe)?;
        let served_from = response.get_uri().to_string();
        let text = response.body_mut().read_to_string().map_err(describe)?;
        Ok((text, served_from))
    }

    pub fn json<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
    ) -> Result<T, String> {
        let mut request = self.agent.get(url).query_pairs(query.iter().copied());
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.call().map_err(describe)?.body_mut().read_json().map_err(describe)
    }

    /// Downloads `url` into `dir` as `<stem>.<ext>`, where the extension comes from the
    /// server's answer and must be one of `extensions`.
    pub fn download(
        &self,
        url: &str,
        dir: &Path,
        stem: &str,
        extensions: &[&str],
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, String> {
        let response = self.agent.get(url).call().map_err(describe)?;
        let header = |name: &str| {
            response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
        };
        let served_from = response.get_uri().path().to_owned();
        let extension = [
            header("content-disposition").as_deref().and_then(extension_of_disposition),
            header("content-type").as_deref().and_then(extension_of_type),
            extension_of_path(&served_from),
        ]
        .into_iter()
        .flatten()
        .find(|ext| extensions.contains(&ext.as_str()))
        .ok_or("the server sent a file of an unexpected type")?;
        let total = header("content-length").and_then(|v| v.parse::<u64>().ok());
        if total.is_some_and(|total| total > MAX_DOWNLOAD) {
            return Err("the file is too large".into());
        }

        let target = dir.join(format!("{stem}.{extension}"));
        let partial = dir.join(format!("{stem}.{extension}.part"));
        let result = (|| -> Result<(), String> {
            let mut file = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
            let mut reader = response.into_body().into_with_config().limit(MAX_DOWNLOAD).reader();
            let mut buffer = vec![0u8; 1 << 16];
            let mut received = 0u64;
            progress(0, total);
            loop {
                let read = reader.read(&mut buffer).map_err(|e| format!("download failed: {e}"))?;
                if read == 0 {
                    break;
                }
                file.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
                received += read as u64;
                progress(received, total);
            }
            if total.is_some_and(|total| received != total) {
                return Err("the download was cut short".into());
            }
            file.flush().map_err(|e| e.to_string())?;
            drop(file);
            std::fs::rename(&partial, &target).map_err(|e| e.to_string())
        })();
        match result {
            Ok(()) => Ok(target),
            Err(err) => {
                let _ = std::fs::remove_file(&partial);
                Err(err)
            }
        }
    }
}

fn extension_of_path(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    (!extension.is_empty() && extension.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(extension)
}

fn extension_of_disposition(value: &str) -> Option<String> {
    let name = value.split("filename=").nth(1)?.split(';').next()?.trim().trim_matches('"');
    extension_of_path(name)
}

fn extension_of_type(value: &str) -> Option<String> {
    let extension = match value.split(';').next()?.trim().to_ascii_lowercase().as_str() {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        _ => return None,
    };
    Some(extension.to_owned())
}

/// Percent-encodes `text` for use inside a URL path segment or query value.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_come_from_headers_or_the_path() {
        assert_eq!(
            extension_of_disposition(r#"attachment; filename="tokyo-rain.1920x1080.mp4""#)
                .as_deref(),
            Some("mp4")
        );
        assert_eq!(extension_of_type("image/jpeg; charset=binary").as_deref(), Some("jpg"));
        assert_eq!(extension_of_path("/full/w5/wallhaven-w5wjqx.JPG").as_deref(), Some("jpg"));
        assert_eq!(extension_of_path("/dl/hd/9963/"), None);
    }

    #[test]
    fn encoding_escapes_everything_unsafe() {
        assert_eq!(encode("neon city/2 & more"), "neon%20city%2F2%20%26%20more");
    }
}
