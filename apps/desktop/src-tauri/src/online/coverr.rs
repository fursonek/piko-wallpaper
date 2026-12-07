//! Coverr (coverr.co): free stock videos, through its API. The user brings a free key.
//!
//! The API is meant for offering Coverr's library inside other apps. In return Coverr asks
//! that the app shows its logo, linked to coverr.co, next to the results.

use serde::Deserialize;

use super::http::Http;
use super::{Item, ItemKind, Page, Source, Variant, slug};

const PER_PAGE: u32 = 24;

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    page: u32,
    #[serde(default)]
    pages: u32,
    #[serde(default)]
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    id: String,
    #[serde(default)]
    title: String,
    thumbnail: Option<String>,
    poster: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    max_width: Option<u32>,
    max_height: Option<u32>,
    urls: Option<Urls>,
}

#[derive(Deserialize)]
struct Urls {
    mp4: Option<String>,
    mp4_preview: Option<String>,
}

pub fn search(http: &Http, text: &str, cursor: Option<&str>, key: &str) -> Result<Page, String> {
    // Pages are counted from zero.
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(0).to_string();
    let per_page = PER_PAGE.to_string();
    let mut query = vec![
        ("page", page.as_str()),
        ("page_size", per_page.as_str()),
        // Signed file addresses come with the list only when asked for.
        ("urls", "true"),
        ("filter", "is_vertical:false"),
    ];
    if !text.is_empty() {
        query.push(("query", text));
    }
    Ok(convert(http.json("https://api.coverr.co/videos", &query, &[("x-api-key", key)])?))
}

fn convert(answer: Answer) -> Page {
    let next = (answer.page + 1 < answer.pages).then(|| (answer.page + 1).to_string());
    let items = answer
        .hits
        .into_iter()
        .filter_map(|hit| {
            let urls = hit.urls?;
            let title = match hit.title.trim() {
                "" => format!("Coverr video {}", hit.id),
                title => title.to_owned(),
            };
            let label = match (hit.max_width, hit.max_height) {
                (Some(w), Some(h)) => format!("{w} x {h}"),
                _ => "Video".into(),
            };
            Some(Item {
                source: Source::Coverr,
                wallpaper_id: format!("coverr.{}-{}", slug(&title), slug(&hit.id)),
                title,
                author: None,
                kind: ItemKind::Video,
                thumb: hit.thumbnail.or(hit.poster)?,
                thumb_is_file: false,
                preview_video: urls.mp4_preview,
                page: None,
                license: Some("Coverr License".into()),
                tags: hit.tags.into_iter().take(8).collect(),
                variants: vec![Variant {
                    label,
                    url: urls.mp4?,
                    width: hit.max_width,
                    height: hit.max_height,
                }],
                default_variant: 0,
            })
        })
        .collect();
    Page { items, next, unsupported: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_an_api_answer() {
        let answer: Answer = serde_json::from_str(
            r#"{"page":0,"pages":50,"page_size":24,"total":3602,"hits":[
            {"id":"S1YbPl1NfI","title":"Rain on a Window at Night",
             "poster":"https://storage.coverr.co/p/Qats","thumbnail":"https://storage.coverr.co/t/Qats",
             "description":"Drops run down the glass","is_vertical":false,
             "tags":["rain","window","night"],"aspect_ratio":"16:9","duration":11.6,
             "max_height":1152,"max_width":2048,
             "urls":{"mp4":"https://storage.coverr.co/videos/Qats?token=abc",
                     "mp4_preview":"https://storage.coverr.co/videos/Qats/preview?token=abc",
                     "mp4_download":"https://storage.coverr.co/videos/Qats/download?token=abc&filename=Rain"}},
            {"id":"nourls","title":"Listed without files","thumbnail":"https://storage.coverr.co/t/x"}]}"#,
        )
        .unwrap();
        let page = convert(answer);
        assert_eq!(page.next.as_deref(), Some("1"));
        assert_eq!(page.items.len(), 1, "an item without files is left out");
        let item = &page.items[0];
        assert_eq!(item.wallpaper_id, "coverr.rain-on-a-window-at-night-s1ybpl1nfi");
        assert!(piko_core::manifest::is_valid_id(&item.wallpaper_id));
        assert_eq!(item.variants[0].label, "2048 x 1152");
        assert_eq!(item.tags, ["rain", "window", "night"]);
        assert!(super::super::check_url(Source::Coverr, &item.variants[0].url).is_ok());
        assert!(super::super::check_url(Source::Coverr, &item.thumb).is_ok());

        let last: Answer = serde_json::from_str(r#"{"page":49,"pages":50,"hits":[]}"#).unwrap();
        assert_eq!(convert(last).next, None);
    }
}
