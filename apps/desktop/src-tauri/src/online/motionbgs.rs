//! MotionBGs (motionbgs.com): a large collection of looping video wallpapers.
//!
//! The site has no API, so its listing pages are read as HTML. Only what a visitor's browser
//! would request is fetched: one listing page per search, and a file when the user asks.

use super::http::{Http, encode};
use super::{Item, ItemKind, Page, Source, Variant, slug, title_from_slug};

const ORIGIN: &str = "https://motionbgs.com";

pub fn search(http: &Http, text: &str, cursor: Option<&str>) -> Result<Page, String> {
    let url = match cursor {
        // The cursor is the next page's address as the site itself gave it.
        Some(next) if super::is_on_host(next, "motionbgs.com") => next.to_owned(),
        Some(_) => return Err("invalid page".into()),
        None if text.is_empty() => format!("{ORIGIN}/"),
        None => format!("{ORIGIN}/search?q={}", encode(text)),
    };
    let (html, served_from) = http.text(&url)?;
    Ok(parse(&html, &served_from))
}

/// Value of an HTML attribute that starts at the beginning of `text`: quoted or bare.
fn attribute_value(text: &str) -> &str {
    match text.chars().next() {
        Some(quote @ ('"' | '\'')) => text[1..].split(quote).next().unwrap_or_default(),
        _ => text.split([' ', '>', '\n', '\t']).next().unwrap_or_default(),
    }
}

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.find(marker).map(|at| &text[at + marker.len()..])
}

fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub(crate) fn parse(html: &str, served_from: &str) -> Page {
    let mut items: Vec<Item> = Vec::new();
    // Every result is `<a title="... live wallpaper" href=/slug> <figure>...</figure>
    // <span class=ttl>Title</span> <span class=frm> 4K </span> </a>`.
    for chunk in html.split("<a ").skip(1) {
        let chunk = chunk.split("</a>").next().unwrap_or_default();
        let Some(href) = after(chunk, "href=").map(attribute_value) else { continue };
        let Some(media) = after(chunk, "/media/") else { continue };
        let page_slug = href.trim_matches('/');
        if !href.starts_with('/') || page_slug.is_empty() || page_slug.contains(['/', ':', '?']) {
            continue;
        }
        // "9963/tokyo-midnight-rain.3840x2160.jpg"
        let media = media.split([' ', '>', '"', '\'']).next().unwrap_or_default();
        let Some((id, file)) = media.split_once('/') else { continue };
        // The first mention may be the WebP rendition of the same still.
        let file = file.strip_suffix(".webp").unwrap_or(file);
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || !file.ends_with(".jpg") {
            continue;
        }

        let title = after(chunk, "class=ttl>")
            .or_else(|| after(chunk, "class=\"ttl\">"))
            .and_then(|rest| rest.split('<').next())
            .map(|title| unescape(title.trim()))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| title_from_slug(page_slug));
        let is_4k = after(chunk, "class=frm>")
            .or_else(|| after(chunk, "class=\"frm\">"))
            .and_then(|rest| rest.split('<').next())
            .is_some_and(|format| format.trim().eq_ignore_ascii_case("4k"));

        let mut variants = vec![Variant {
            label: "Full HD".into(),
            url: format!("{ORIGIN}/dl/hd/{id}"),
            width: Some(1920),
            height: Some(1080),
        }];
        if is_4k {
            variants.push(Variant {
                label: "4K".into(),
                url: format!("{ORIGIN}/dl/4k/{id}"),
                width: Some(3840),
                height: Some(2160),
            });
        }
        let wallpaper_id = format!("motionbgs.{}", slug(page_slug));
        if items.iter().any(|item| item.wallpaper_id == wallpaper_id) {
            continue;
        }
        items.push(Item {
            source: Source::Motionbgs,
            wallpaper_id,
            title,
            author: None,
            kind: ItemKind::Video,
            thumb: format!("{ORIGIN}/i/c/546x308/media/{id}/{file}"),
            thumb_is_file: false,
            // The small clip is named after the still: "name.3840x2160.jpg" has "name.960x540.mp4".
            preview_video: file
                .split('.')
                .next()
                .map(|name| format!("{ORIGIN}/media/{id}/{name}.960x540.mp4")),
            page: Some(format!("{ORIGIN}/{page_slug}")),
            license: None,
            tags: Vec::new(),
            variants,
            default_variant: 0,
        });
    }

    // Listings link to their next page as `<current>/<n>/`; pick the page after this one.
    let current = served_from.trim_end_matches('/');
    let (base, number) = match current.rsplit_once('/') {
        Some((base, last)) if last.parse::<u32>().is_ok() && base.len() > ORIGIN.len() - 1 => {
            (base, last.parse::<u32>().unwrap_or(1))
        }
        _ => (current, 1),
    };
    let next = format!("{base}/{}/", number + 1);
    let next_path = next.strip_prefix(ORIGIN).unwrap_or(&next);
    let has_next = !next.contains('?')
        && (html.contains(&format!("href={next_path}"))
            || html.contains(&format!("href=\"{next_path}\""))
            || html.contains(&format!("href={next}"))
            || html.contains(&format!("href=\"{next}\"")));
    Page { items, next: has_next.then_some(next), unsupported: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"<link href=https://motionbgs.com/tag:rain/2/ rel=next>
<div class=tmb><a title="Tokyo Midnight Rain live wallpaper" href=/tokyo-midnight-rain> <figure><picture>
<source srcset=/i/c/364x205/media/9963/tokyo-midnight-rain.3840x2160.jpg.webp type=image/webp>
<img alt="tokyo midnight rain live wallpaper" height=205 src=/i/c/364x205/media/9963/tokyo-midnight-rain.3840x2160.jpg width=364></picture></figure>
<span class=ttl>Tokyo Midnight Rain</span> <span class=frm> 4K </span> </a><a title="Rainy Forest live wallpaper" href=/rainy-forest> <figure><picture>
<img src=/i/c/364x205/media/3510/rainy-forest.jpg width=364></picture></figure> <span class=ttl>Rainy &amp; Forest</span> <span class=frm> HD </span> </a>
<a href=/tag:nature/><img src=/i/c/48x48/media/5296/orange-train-at-sunset.jpg></a>
<a href=/page/about>About</a></div>"#;

    #[test]
    fn parses_results_and_the_next_page() {
        let page = parse(LISTING, "https://motionbgs.com/tag:rain/");
        assert_eq!(page.items.len(), 2, "tag and site links are not results");

        let first = &page.items[0];
        assert_eq!(first.wallpaper_id, "motionbgs.tokyo-midnight-rain");
        assert_eq!(first.title, "Tokyo Midnight Rain");
        assert_eq!(
            first.thumb,
            "https://motionbgs.com/i/c/546x308/media/9963/tokyo-midnight-rain.3840x2160.jpg"
        );
        assert_eq!(
            first.preview_video.as_deref(),
            Some("https://motionbgs.com/media/9963/tokyo-midnight-rain.960x540.mp4")
        );
        assert_eq!(first.variants.len(), 2);
        assert_eq!(first.variants[1].url, "https://motionbgs.com/dl/4k/9963");

        assert_eq!(page.items[1].title, "Rainy & Forest");
        assert_eq!(page.items[1].variants.len(), 1);
        assert_eq!(page.next.as_deref(), Some("https://motionbgs.com/tag:rain/2/"));
    }

    #[test]
    fn last_page_has_no_next() {
        let page = parse(LISTING, "https://motionbgs.com/tag:rain/2/");
        assert_eq!(page.next, None);
        assert_eq!(parse("", "https://motionbgs.com/search?q=x").next, None);
    }
}
