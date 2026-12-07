//! Wallhaven (wallhaven.cc): still wallpapers, through its public API. No key is needed for
//! the safe-for-work catalogue, which is all that is asked for.

use serde::Deserialize;

use super::http::Http;
use super::{Item, ItemKind, Page, Source, Variant};

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    data: Vec<Wallpaper>,
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Meta {
    current_page: u32,
    last_page: u32,
}

#[derive(Deserialize)]
struct Wallpaper {
    id: String,
    url: Option<String>,
    path: String,
    dimension_x: Option<u32>,
    dimension_y: Option<u32>,
    category: Option<String>,
    thumbs: Thumbs,
}

#[derive(Deserialize)]
struct Thumbs {
    large: Option<String>,
    small: Option<String>,
}

pub fn search(http: &Http, text: &str, cursor: Option<&str>) -> Result<Page, String> {
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(1).to_string();
    let mut query = vec![
        // General, anime and people; safe for work only.
        ("categories", "111"),
        ("purity", "100"),
        ("atleast", "1920x1080"),
        ("ratios", "landscape"),
        ("page", page.as_str()),
    ];
    if text.is_empty() {
        query.extend([("sorting", "toplist"), ("topRange", "1M")]);
    } else {
        query.extend([("q", text), ("sorting", "relevance")]);
    }
    let answer: Answer = http.json("https://wallhaven.cc/api/v1/search", &query, &[])?;
    Ok(convert(answer))
}

fn convert(answer: Answer) -> Page {
    let next = answer
        .meta
        .filter(|meta| meta.current_page < meta.last_page)
        .map(|meta| (meta.current_page + 1).to_string());
    let items = answer
        .data
        .into_iter()
        .filter(|w| w.id.bytes().all(|b| b.is_ascii_alphanumeric()) && !w.id.is_empty())
        .filter_map(|w| {
            let thumb = w.thumbs.large.or(w.thumbs.small)?;
            let label = match (w.dimension_x, w.dimension_y) {
                (Some(x), Some(y)) => format!("{x} x {y}"),
                _ => "Original".into(),
            };
            Some(Item {
                source: Source::Wallhaven,
                wallpaper_id: format!("wallhaven.{}", w.id.to_ascii_lowercase()),
                title: format!("Wallhaven {}", w.id),
                author: None,
                kind: ItemKind::Image,
                thumb,
                thumb_is_file: false,
                preview_video: None,
                page: w.url,
                license: None,
                tags: w.category.into_iter().collect(),
                variants: vec![Variant {
                    label,
                    url: w.path,
                    width: w.dimension_x,
                    height: w.dimension_y,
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
            r#"{"data":[{"id":"w5wjqx","url":"https://wallhaven.cc/w/w5wjqx","views":158,
            "purity":"sfw","category":"general","dimension_x":1920,"dimension_y":1080,
            "file_type":"image/jpeg","path":"https://w.wallhaven.cc/full/w5/wallhaven-w5wjqx.jpg",
            "thumbs":{"large":"https://th.wallhaven.cc/lg/w5/w5wjqx.jpg",
            "original":"https://th.wallhaven.cc/orig/w5/w5wjqx.jpg",
            "small":"https://th.wallhaven.cc/small/w5/w5wjqx.jpg"}}],
            "meta":{"current_page":1,"last_page":7,"per_page":24,"total":160}}"#,
        )
        .unwrap();
        let page = convert(answer);
        assert_eq!(page.next.as_deref(), Some("2"));
        let item = &page.items[0];
        assert_eq!(item.wallpaper_id, "wallhaven.w5wjqx");
        assert_eq!(item.kind, ItemKind::Image);
        assert_eq!(item.variants[0].label, "1920 x 1080");
        assert!(super::super::check_url(Source::Wallhaven, &item.variants[0].url).is_ok());
    }
}
