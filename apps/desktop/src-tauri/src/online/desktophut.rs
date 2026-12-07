//! DesktopHut (desktophut.com): a large collection of looping video wallpapers.
//!
//! The site has no API, so its listing pages are read as HTML. A listing does not say where
//! the file is; that is on the wallpaper's own page, which is read when the user asks for
//! the download.

use super::http::{Http, encode};
use super::{Item, ItemKind, Page, Source, Variant, decode_entities, slug};

const ORIGIN: &str = "https://www.desktophut.com";
const HOST: &str = "desktophut.com";

pub fn search(http: &Http, text: &str, cursor: Option<&str>) -> Result<Page, String> {
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(1);
    let base = if text.is_empty() {
        format!("{ORIGIN}/")
    } else {
        format!("{ORIGIN}/search/{}", encode(text))
    };
    let url = if page > 1 { format!("{base}?page={page}") } else { base };
    let (html, _) = http.text(&url)?;
    Ok(parse(&html, page))
}

fn attribute<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let rest = &html[html.find(&format!("{name}=\""))? + name.len() + 2..];
    rest.split('"').next()
}

pub(crate) fn parse(html: &str, page: u32) -> Page {
    let mut items: Vec<Item> = Vec::new();
    // Every result is `<a href="/slug" class="... wallpaper-card" title="Name — animated
    // wallpaper"> <img src="still"> <video data-src="small clip"></video> ... </a>`.
    for chunk in html.split("<a href=\"").skip(1) {
        let chunk = chunk.split("</a>").next().unwrap_or_default();
        let (href, rest) = chunk.split_once('"').unwrap_or_default();
        let opening = rest.split('>').next().unwrap_or_default();
        let page_slug = href.trim_matches('/');
        if !opening.contains("wallpaper-card\"")
            || !href.starts_with('/')
            || page_slug.is_empty()
            || page_slug.contains(['/', '?', '#', ':'])
        {
            continue;
        }
        let Some(thumb) = rest.find("<img ").and_then(|at| attribute(&rest[at..], "src")) else {
            continue;
        };
        if !super::is_on_host(thumb, HOST) {
            continue;
        }
        // The card's heading is the plain name; the link's title wraps it in other words.
        let heading = rest
            .split_once("card-title\">")
            .and_then(|(_, heading)| heading.split('<').next())
            .map(decode_entities);
        let title = heading
            .or_else(|| {
                attribute(opening, "title").map(decode_entities).map(|title| {
                    title.split(" \u{2014} ").next().unwrap_or_default().trim().to_owned()
                })
            })
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| super::title_from_slug(page_slug));
        let wallpaper_id = format!("desktophut.{}", slug(page_slug));
        if items.iter().any(|item| item.wallpaper_id == wallpaper_id) {
            continue;
        }
        let page_url = format!("{ORIGIN}/{page_slug}");
        items.push(Item {
            source: Source::Desktophut,
            wallpaper_id,
            title,
            author: None,
            kind: ItemKind::Video,
            thumb: thumb.to_owned(),
            thumb_is_file: false,
            preview_video: attribute(rest, "data-src")
                .filter(|clip| super::is_on_host(clip, HOST))
                .map(str::to_owned),
            page: Some(page_url.clone()),
            license: None,
            tags: Vec::new(),
            // The wallpaper's page; `file_url` turns it into the file.
            variants: vec![Variant {
                label: "Video".into(),
                url: page_url,
                width: None,
                height: None,
            }],
            default_variant: 0,
        });
    }
    let has_next = html.contains(&format!("?page={}\"", page + 1));
    Page { items, next: has_next.then(|| (page + 1).to_string()), unsupported: 0 }
}

/// Reads a wallpaper's page and returns the address of its video file.
pub fn file_url(http: &Http, page_url: &str) -> Result<String, String> {
    if !super::is_on_host(page_url, HOST) {
        return Err(format!("refusing to read an unexpected address: {page_url}"));
    }
    let (html, _) = http.text(page_url)?;
    file_in(&html).ok_or_else(|| "this wallpaper's page does not name a video file".into())
}

fn file_in(html: &str) -> Option<String> {
    let marker = "https://media.desktophut.com/files/";
    let rest = &html[html.find(marker)?..];
    let url = rest.split(['"', '\'', ' ', '<', '\\']).next()?;
    url.ends_with(".mp4").then(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"<div class="home-grid">
<a href="/jdm-supra-in-the-rain-live-wallpaper-96ks" class="wallpaper-card" title="JDM Supra in the Rain Live Wallpaper — animated wallpaper" aria-label="x">
  <img src="https://www.desktophut.com/images/M7DT-jdm-supra.webp" width="480" height="270" alt="x">
  <video class="card-preview-video" muted loop preload="none" data-src="https://media.desktophut.com/previews/jdm-supra-96ks-preview.mp4"></video>
  <h3 class="card-title">JDM Supra in the Rain Live Wallpaper</h3>
</a>
<a href="/tom-&amp;-jerry" class="wallpaper-card" title="Tom &amp; Jerry — animated wallpaper">
  <img src="https://www.desktophut.com/images/tj.jpg"><video data-src="https://evil.example/x.mp4"></video></a>
<a href="/black-hole-fi33" class="wallpaper-card" title="Download Black Hole live wallpaper (4K/HD)">
  <img src="https://www.desktophut.com/images/bh.webp"><h3 class="card-title">Black Hole Live Wallpaper</h3></a>
<a href="/category/anime" class="nav-link">Anime</a>
<a href="/outside" class="wallpaper-card" title="x"><img src="https://evil.example/a.webp"></a>
</div>
<a href="https://www.desktophut.com/search/rain?page=2">Next</a>"#;

    #[test]
    fn parses_cards_and_ignores_the_rest() {
        let page = parse(LISTING, 1);
        assert_eq!(page.next.as_deref(), Some("2"));
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.items[2].title, "Black Hole Live Wallpaper");
        let first = &page.items[0];
        assert_eq!(first.wallpaper_id, "desktophut.jdm-supra-in-the-rain-live-wallpaper-96ks");
        assert_eq!(first.title, "JDM Supra in the Rain Live Wallpaper");
        assert!(first.preview_video.as_deref().unwrap().ends_with("96ks-preview.mp4"));
        assert_eq!(
            first.variants[0].url,
            "https://www.desktophut.com/jdm-supra-in-the-rain-live-wallpaper-96ks"
        );
        assert_eq!(page.items[1].title, "Tom & Jerry");
        assert_eq!(page.items[1].preview_video, None, "clips elsewhere are not played");
        assert_eq!(parse(LISTING, 2).next, None);
    }

    #[test]
    fn finds_the_file_on_a_wallpaper_page() {
        let html = r#"<video src="https://media.desktophut.com/previews/a-player.mp4"></video>
            <button data-wallpaper-url="https://www.desktophut.com/files/K-a.mp4"></button>
            <script>var file = "https://media.desktophut.com/files/K-a.mp4";</script>"#;
        let url = file_in(html).unwrap();
        assert_eq!(url, "https://media.desktophut.com/files/K-a.mp4");
        assert!(super::super::check_url(Source::Desktophut, &url).is_ok());
        assert_eq!(file_in("<p>https://media.desktophut.com/files/readme.txt</p>"), None);
    }
}
