//! Online and on-disk sources of wallpapers: searching them and bringing a result into the
//! library.
//!
//! All network access of Piko Wallpaper happens here, in the desktop app, and only when the
//! user searches or downloads. The engine never talks to the network.

mod coverr;
mod desktophut;
mod http;
mod lw4f;
mod motionbgs;
mod pexels;
mod pixabay;
mod wallhaven;
mod wallpaper_engine;

use std::path::{Path, PathBuf};

use piko_core::ImportMeta;
use serde::{Deserialize, Serialize};

pub use http::Http;

/// Where wallpapers can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Motionbgs,
    /// LiveWallpapers4Free.
    Lw4f,
    Desktophut,
    Wallhaven,
    Pexels,
    Pixabay,
    Coverr,
    /// Wallpapers the user subscribed to in Wallpaper Engine, read from the Steam folder.
    WallpaperEngine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Video,
    Image,
}

/// One downloadable file of an item, e.g. a resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub label: String,
    /// An `https` URL, or a file path for sources on disk.
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// A search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub source: Source,
    /// Id the wallpaper gets in the library; the same item always maps to the same id.
    pub wallpaper_id: String,
    pub title: String,
    pub author: Option<String>,
    pub kind: ItemKind,
    /// Thumbnail: a URL, or a file path when `thumb_is_file`.
    pub thumb: String,
    pub thumb_is_file: bool,
    /// A small looping clip to play on hover.
    pub preview_video: Option<String>,
    /// The item's page at its source.
    pub page: Option<String>,
    pub license: Option<String>,
    pub tags: Vec<String>,
    /// Best first is not implied; `default_variant` is the one to take without asking.
    pub variants: Vec<Variant>,
    pub default_variant: usize,
}

/// One page of search results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Page {
    pub items: Vec<Item>,
    /// Pass back to get the following page; `None` on the last one.
    pub next: Option<String>,
    /// Items left out because their type cannot be played yet.
    pub unsupported: u32,
}

/// What a search needs.
#[derive(Debug, Clone, Deserialize)]
pub struct Query {
    pub source: Source,
    #[serde(default)]
    pub text: String,
    /// `Page::next` of the previous page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// The user's API key, for sources that need one.
    #[serde(default)]
    pub key: Option<String>,
}

pub fn search(http: &Http, query: &Query) -> Result<Page, String> {
    let text = query.text.trim();
    let cursor = query.cursor.as_deref();
    let key = query.key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    match query.source {
        Source::Motionbgs => motionbgs::search(http, text, cursor),
        Source::Lw4f => lw4f::search(http, text, cursor),
        Source::Desktophut => desktophut::search(http, text, cursor),
        Source::Wallhaven => wallhaven::search(http, text, cursor),
        Source::Pexels => pexels::search(http, text, cursor, key.ok_or(NO_KEY)?),
        Source::Pixabay => pixabay::search(http, text, cursor, key.ok_or(NO_KEY)?),
        Source::Coverr => coverr::search(http, text, cursor, key.ok_or(NO_KEY)?),
        Source::WallpaperEngine => Ok(wallpaper_engine::search(text, cursor)),
    }
}

const NO_KEY: &str = "this source needs an API key";

/// Hosts a source's files may be downloaded from. A download URL comes back from the
/// webview, so it is checked again here instead of being trusted.
fn allowed_hosts(source: Source) -> &'static [&'static str] {
    match source {
        Source::Motionbgs => &["motionbgs.com"],
        Source::Lw4f => &["livewallpapers4free.com"],
        Source::Desktophut => &["desktophut.com"],
        Source::Wallhaven => &["wallhaven.cc"],
        Source::Pexels => &["pexels.com"],
        Source::Pixabay => &["pixabay.com"],
        Source::Coverr => &["coverr.co"],
        Source::WallpaperEngine => &[],
    }
}

/// `true` when `url` is an `https` URL on `host` or one of its subdomains.
fn is_on_host(url: &str, host: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // No credentials or ports: `https://good.com@evil.com/` must not pass.
    if authority.contains(['@', ':']) {
        return false;
    }
    let authority = authority.to_ascii_lowercase();
    authority == host || authority.ends_with(&format!(".{host}"))
}

fn check_url(source: Source, url: &str) -> Result<(), String> {
    if allowed_hosts(source).iter().any(|host| is_on_host(url, host)) {
        Ok(())
    } else {
        Err(format!("refusing to download from an unexpected address: {url}"))
    }
}

/// A file ready to be imported, with what is known about it.
pub struct Fetched {
    pub file: PathBuf,
    pub preview: Option<PathBuf>,
    pub meta: ImportMeta,
    /// Files to delete once the import is done.
    pub temporary: Vec<PathBuf>,
}

/// Gets the chosen variant of `item` onto disk. `progress` is called with the bytes received
/// so far and the total, when the server says it.
pub fn fetch(
    http: &Http,
    item: &Item,
    variant: usize,
    downloads: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Fetched, String> {
    let chosen = item
        .variants
        .get(variant)
        .or_else(|| item.variants.get(item.default_variant))
        .ok_or("this item has nothing to download")?;
    if !piko_core::manifest::is_valid_id(&item.wallpaper_id) {
        return Err(format!("`{}` is not a valid wallpaper id", item.wallpaper_id));
    }
    let meta = ImportMeta {
        id: item.wallpaper_id.clone(),
        name: item.title.clone(),
        author: item.author.clone(),
        license: item.license.clone(),
        description: item.page.clone(),
        tags: item.tags.clone(),
    };

    if item.source == Source::WallpaperEngine {
        let file = wallpaper_engine::checked_path(&chosen.url)?;
        let preview =
            item.thumb_is_file.then(|| wallpaper_engine::checked_path(&item.thumb).ok()).flatten();
        return Ok(Fetched { file, preview, meta, temporary: Vec::new() });
    }

    check_url(item.source, &chosen.url)?;
    let url = match item.source {
        // A search result only names the wallpaper's page; the file is found there.
        Source::Desktophut => desktophut::file_url(http, &chosen.url)?,
        _ => chosen.url.clone(),
    };
    check_url(item.source, &url)?;
    std::fs::create_dir_all(downloads).map_err(|e| e.to_string())?;
    let extensions: &[&str] = match item.kind {
        ItemKind::Video => &["mp4", "webm", "mov", "m4v"],
        ItemKind::Image => &["jpg", "jpeg", "png", "webp"],
    };
    let file = http.download(&url, downloads, &item.wallpaper_id, extensions, progress)?;
    let mut temporary = vec![file.clone()];

    // A still for the library, so a video does not have to be decoded just to list it.
    let mut preview = None;
    if item.kind == ItemKind::Video
        && !item.thumb_is_file
        && check_url(item.source, &item.thumb).is_ok()
    {
        let name = format!("{}.thumb", item.wallpaper_id);
        if let Ok(path) = http.download(
            &item.thumb,
            downloads,
            &name,
            &["jpg", "jpeg", "png", "webp"],
            &mut |_, _| {},
        ) {
            temporary.push(path.clone());
            preview = Some(path);
        }
    }
    Ok(Fetched { file, preview, meta, temporary })
}

/// Directories whose files the webview may show as thumbnails of on-disk sources.
pub fn thumbnail_dirs() -> Vec<PathBuf> {
    wallpaper_engine::content_dirs()
}

/// Text from an HTML page or attribute with its character references resolved.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            name => {
                let code = name.strip_prefix('#')?;
                let number = match code.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => code.parse().ok()?,
                };
                char::from_u32(number)
            }
        });
        match (decoded, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// Turns free text into the part of a wallpaper id after the source prefix.
fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(80).collect();
    if slug.is_empty() { "wallpaper".into() } else { slug }
}

/// "rainy-night-in-city" becomes "Rainy Night In City".
fn title_from_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_urls_on_the_sources_own_hosts_pass() {
        assert!(check_url(Source::Motionbgs, "https://motionbgs.com/dl/hd/1").is_ok());
        assert!(check_url(Source::Wallhaven, "https://w.wallhaven.cc/full/a/b.jpg").is_ok());
        for bad in [
            "http://motionbgs.com/dl/hd/1",
            "https://motionbgs.com.evil.example/dl/hd/1",
            "https://evilmotionbgs.com/x",
            "https://motionbgs.com@evil.example/x",
            "https://motionbgs.com:8443/x",
            "file:///C:/Windows/win.ini",
            "C:\\Windows\\win.ini",
        ] {
            assert!(check_url(Source::Motionbgs, bad).is_err(), "{bad}");
        }
        assert!(check_url(Source::WallpaperEngine, "https://motionbgs.com/x").is_err());
    }

    #[test]
    fn character_references_are_resolved() {
        assert_eq!(
            decode_entities("Tom &amp; Jerry &#8211; 4K &#x27;loop&#39;"),
            "Tom & Jerry – 4K 'loop'"
        );
        assert_eq!(
            decode_entities("R&D & more &bogus; &#99999999;"),
            "R&D & more &bogus; &#99999999;"
        );
    }

    #[test]
    fn slugs_and_titles() {
        assert_eq!(slug("  Tokyo: Midnight Rain!  "), "tokyo-midnight-rain");
        assert_eq!(slug("日本"), "wallpaper");
        assert_eq!(title_from_slug("rainy-night-in-city"), "Rainy Night In City");
    }
}
