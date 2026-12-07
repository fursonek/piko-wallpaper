//! Pixabay (pixabay.com): free stock videos, through its API. The user brings a free key.

use serde::Deserialize;

use super::http::Http;
use super::{Item, ItemKind, Page, Source, Variant, slug};

const PER_PAGE: u32 = 24;

#[derive(Deserialize)]
struct Answer {
    #[serde(default, rename = "totalHits")]
    total_hits: u32,
    #[serde(default)]
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    id: u64,
    #[serde(rename = "pageURL")]
    page_url: Option<String>,
    #[serde(default)]
    tags: String,
    user: Option<String>,
    videos: Videos,
}

#[derive(Deserialize)]
struct Videos {
    large: Option<File>,
    medium: Option<File>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    url: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    thumbnail: Option<String>,
}

pub fn search(http: &Http, text: &str, cursor: Option<&str>, key: &str) -> Result<Page, String> {
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(1);
    let (page_text, per_page) = (page.to_string(), PER_PAGE.to_string());
    let mut query = vec![
        ("key", key),
        ("safesearch", "true"),
        ("per_page", per_page.as_str()),
        ("page", page_text.as_str()),
    ];
    if text.is_empty() {
        query.push(("order", "popular"));
    } else {
        query.push(("q", text));
    }
    Ok(convert(http.json("https://pixabay.com/api/videos/", &query, &[])?, page))
}

fn convert(answer: Answer, page: u32) -> Page {
    let next = (page * PER_PAGE < answer.total_hits).then(|| (page + 1).to_string());
    let items = answer
        .hits
        .into_iter()
        .filter_map(|hit| {
            // An empty URL means that size does not exist for this video.
            let files: Vec<File> = [hit.videos.medium, hit.videos.large]
                .into_iter()
                .flatten()
                .filter(|f| !f.url.is_empty() && f.width >= 1280 && f.width >= f.height)
                .collect();
            let thumb = files.iter().find_map(|f| f.thumbnail.clone())?;
            let default_variant = files.iter().position(|f| f.width >= 1920).unwrap_or(0);
            let tags: Vec<String> = hit
                .tags
                .split(',')
                .map(|tag| tag.trim().to_owned())
                .filter(|tag| !tag.is_empty())
                .collect();
            let title = match tags.first() {
                Some(first) => {
                    let mut chars = first.chars();
                    chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>())?
                }
                None => format!("Pixabay video {}", hit.id),
            };
            Some(Item {
                source: Source::Pixabay,
                wallpaper_id: format!("pixabay.{}-{}", slug(&title), hit.id),
                title,
                author: hit.user,
                kind: ItemKind::Video,
                thumb,
                thumb_is_file: false,
                preview_video: None,
                page: hit.page_url,
                license: Some("Pixabay Content License".into()),
                tags,
                variants: files
                    .into_iter()
                    .map(|f| Variant {
                        label: format!("{} x {}", f.width, f.height),
                        url: f.url,
                        width: Some(f.width),
                        height: Some(f.height),
                    })
                    .collect(),
                default_variant,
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
            r#"{"total":900,"totalHits":500,"hits":[{"id":125,
            "pageURL":"https://pixabay.com/videos/id-125/","type":"film",
            "tags":"flowers, yellow, blossom","duration":12,"user":"Coverr-Free-Footage",
            "videos":{
              "large":{"url":"https://cdn.pixabay.com/video/2015/08/08/125-135736646_large.mp4","width":3840,"height":2160,"size":6615235,"thumbnail":"https://cdn.pixabay.com/video/2015/08/08/125-135736646_large.jpg"},
              "medium":{"url":"https://cdn.pixabay.com/video/2015/08/08/125-135736646_medium.mp4","width":1920,"height":1080,"size":3562083,"thumbnail":"https://cdn.pixabay.com/video/2015/08/08/125-135736646_medium.jpg"},
              "small":{"url":"https://cdn.pixabay.com/x_small.mp4","width":1280,"height":720,"size":1,"thumbnail":"https://cdn.pixabay.com/x_small.jpg"},
              "tiny":{"url":"","width":0,"height":0,"size":0,"thumbnail":""}}}]}"#,
        )
        .unwrap();
        let page = convert(answer, 1);
        assert_eq!(page.next.as_deref(), Some("2"));
        let item = &page.items[0];
        assert_eq!(item.title, "Flowers");
        assert_eq!(item.wallpaper_id, "pixabay.flowers-125");
        assert_eq!(item.variants.len(), 2);
        assert_eq!(item.variants[item.default_variant].width, Some(1920));
        assert!(super::super::check_url(Source::Pixabay, &item.variants[0].url).is_ok());
    }
}
