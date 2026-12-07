//! LiveWallpapers4Free (livewallpapers4free.com): looping video wallpapers in several
//! resolutions.
//!
//! The site runs WordPress and answers its public REST API, so a search is one JSON request.
//! The files are listed in the body of each post.

use serde::Deserialize;

use super::http::Http;
use super::{Item, ItemKind, Page, Source, Variant, decode_entities, slug};

const ORIGIN: &str = "https://livewallpapers4free.com";
const PER_PAGE: usize = 24;

#[derive(Deserialize)]
struct Post {
    link: String,
    title: Rendered,
    content: Rendered,
}

#[derive(Deserialize)]
struct Rendered {
    #[serde(default)]
    rendered: String,
}

pub fn search(http: &Http, text: &str, cursor: Option<&str>) -> Result<Page, String> {
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(1);
    let (page_text, per_page) = (page.to_string(), PER_PAGE.to_string());
    let mut query = vec![
        ("per_page", per_page.as_str()),
        ("page", page_text.as_str()),
        ("_fields", "link,title,content"),
    ];
    if !text.is_empty() {
        query.push(("search", text));
    }
    let url = format!("{ORIGIN}/wp-json/wp/v2/posts");
    match http.json::<Vec<Post>>(&url, &query, &[]) {
        Ok(posts) => Ok(convert(posts, page)),
        // Asking for the page after the last one is an error there, not an empty list.
        Err(_) if cursor.is_some() => Ok(Page::default()),
        Err(err) => Err(err),
    }
}

fn attribute<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let rest = &html[html.find(&format!("{name}=\""))? + name.len() + 2..];
    rest.split('"').next()
}

/// `(width, height)` from "HD 1920&#215;1080" or "4K 3840x2160".
fn size(label: &str) -> Option<(u32, u32)> {
    let label = label.replace("&#215;", "x").replace('×', "x");
    label.split_whitespace().find_map(|word| {
        let (width, height) = word.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    })
}

/// The files of a post. Each is announced as "Download <label> wallpaper" followed by a
/// link to `/download/<number>/`.
fn variants(content: &str) -> Vec<Variant> {
    let mut variants: Vec<Variant> = Vec::new();
    for (before, after) in content.split("href=\"").zip(content.split("href=\"").skip(1)) {
        let url = after.split('"').next().unwrap_or_default();
        let Some(number) = url.strip_prefix(&format!("{ORIGIN}/download/")) else { continue };
        if !number.trim_end_matches('/').bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let label = before
            .rsplit("Download ")
            .next()
            .and_then(|rest| rest.split('<').next())
            .map(|label| label.trim().trim_end_matches("wallpaper").trim())
            .unwrap_or_default();
        let size = size(label);
        let label = decode_entities(label).replace('×', " x ");
        if variants.iter().any(|v| v.url == url) {
            continue;
        }
        variants.push(Variant {
            label: if label.is_empty() { "Video".into() } else { label },
            url: url.to_owned(),
            width: size.map(|s| s.0),
            height: size.map(|s| s.1),
        });
    }
    variants
}

fn convert(posts: Vec<Post>, page: u32) -> Page {
    let full = posts.len() == PER_PAGE;
    let items = posts
        .into_iter()
        .filter_map(|post| {
            let content = &post.content.rendered;
            let variants = variants(content);
            if variants.is_empty() {
                return None;
            }
            // Full HD is sharp on most monitors and light to decode; else the nearest above.
            let default_variant = variants
                .iter()
                .position(|v| v.width == Some(1920))
                .or_else(|| variants.iter().position(|v| v.width.is_some_and(|w| w > 1920)))
                .unwrap_or(0);
            let page_slug = post.link.trim_end_matches('/').rsplit('/').next()?;
            let player = &content[content.find("<video")?..];
            Some(Item {
                source: Source::Lw4f,
                wallpaper_id: format!("lw4f.{}", slug(page_slug)),
                title: decode_entities(&post.title.rendered),
                author: None,
                kind: ItemKind::Video,
                thumb: attribute(player, "poster")?.to_owned(),
                thumb_is_file: false,
                preview_video: attribute(player, "src").map(str::to_owned),
                page: Some(post.link.clone()),
                license: None,
                tags: Vec::new(),
                variants,
                default_variant,
            })
        })
        .collect();
    Page { items, next: full.then(|| (page + 1).to_string()), unsupported: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSTS: &str = r##"[{"link":"https://livewallpapers4free.com/batman-rain-and-flame/",
      "title":{"rendered":"Batman &#8211; Rain and Flame"},
      "content":{"rendered":"<video id=\"v\" loop poster=\"https://livewallpapers4free.com/wp-content/uploads/2026/08/batman-HD-live_thumb1.jpg\" width=\"640\"><source src=\"https://livewallpapers4free.com/wp-content/uploads/2026/08/batman-VIDEO.mp4\" type=\"video/mp4\"></video>\n<p><div class=\"box\">\nDownload 4K 3840&#215;2160 wallpaper<br />\n<div><a class=\"dlm-download-link\" title=\"\" href=\"https://livewallpapers4free.com/download/50498/\" rel=\"nofollow\">batman-4k-live.mp4</a></div></div>\n<div class=\"box\">\nDownload HD 1920&#215;1080 wallpaper<br />\n<div><a class=\"dlm-download-link\" href=\"https://livewallpapers4free.com/download/50497/\">batman-HD-live.mp4</a></div></div>\n<a href=\"https://livewallpapers4free.com/the-batman/\">Related</a>"}},
      {"link":"https://livewallpapers4free.com/news/","title":{"rendered":"News"},"content":{"rendered":"<p>No files here.</p>"}}]"##;

    #[test]
    fn reads_files_out_of_a_post() {
        let page = convert(serde_json::from_str(POSTS).unwrap(), 1);
        assert_eq!(page.items.len(), 1, "a post without files is left out");
        assert_eq!(page.next, None, "a short page is the last one");
        let item = &page.items[0];
        assert_eq!(item.wallpaper_id, "lw4f.batman-rain-and-flame");
        assert_eq!(item.title, "Batman \u{2013} Rain and Flame");
        assert_eq!(item.variants.len(), 2);
        assert_eq!(item.variants[0].label, "4K 3840 x 2160");
        assert_eq!(item.variants[item.default_variant].width, Some(1920));
        assert_eq!(
            item.variants[item.default_variant].url,
            "https://livewallpapers4free.com/download/50497/"
        );
        assert!(item.thumb.ends_with("_thumb1.jpg"));
        assert!(item.preview_video.as_deref().unwrap().ends_with("VIDEO.mp4"));
        for url in [&item.thumb, &item.variants[0].url] {
            assert!(super::super::check_url(Source::Lw4f, url).is_ok());
        }
    }
}
