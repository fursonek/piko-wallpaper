//! Pexels (pexels.com): free stock videos, through its API. The user brings a free key.

use serde::Deserialize;

use super::http::Http;
use super::{Item, ItemKind, Page, Source, Variant, slug, title_from_slug};

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    videos: Vec<Video>,
    #[serde(default)]
    page: u32,
    next_page: Option<String>,
}

#[derive(Deserialize)]
struct Video {
    id: u64,
    url: Option<String>,
    image: Option<String>,
    user: Option<User>,
    #[serde(default)]
    video_files: Vec<File>,
}

#[derive(Deserialize)]
struct User {
    name: Option<String>,
}

#[derive(Deserialize)]
struct File {
    file_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    link: String,
}

pub fn search(http: &Http, text: &str, cursor: Option<&str>, key: &str) -> Result<Page, String> {
    let page = cursor.and_then(|c| c.parse::<u32>().ok()).unwrap_or(1).to_string();
    let mut query = vec![("per_page", "24"), ("page", page.as_str())];
    let url = if text.is_empty() {
        "https://api.pexels.com/videos/popular"
    } else {
        query.extend([("query", text), ("orientation", "landscape")]);
        "https://api.pexels.com/videos/search"
    };
    Ok(convert(http.json(url, &query, &[("Authorization", key)])?))
}

fn convert(answer: Answer) -> Page {
    let next = answer.next_page.is_some().then(|| (answer.page.max(1) + 1).to_string());
    let items = answer
        .videos
        .into_iter()
        .filter_map(|video| {
            let mut files: Vec<File> = video
                .video_files
                .into_iter()
                .filter(|f| f.file_type.as_deref() == Some("video/mp4"))
                .filter(|f| f.width.is_some_and(|w| w >= 1280))
                .collect();
            files.sort_by_key(|f| f.width);
            files.dedup_by_key(|f| f.width);
            if files.is_empty() {
                return None;
            }
            // Prefer Full HD: sharp on most monitors and light to decode.
            let default_variant = files
                .iter()
                .position(|f| f.width.is_some_and(|w| w >= 1920))
                .unwrap_or(files.len() - 1);
            let variants = files
                .into_iter()
                .map(|f| Variant {
                    label: match (f.width, f.height) {
                        (Some(w), Some(h)) => format!("{w} x {h}"),
                        _ => "Video".into(),
                    },
                    url: f.link,
                    width: f.width,
                    height: f.height,
                })
                .collect();
            // "https://www.pexels.com/video/waves-on-a-beach-1234/" names the video.
            let name = video
                .url
                .as_deref()
                .and_then(|url| url.trim_end_matches('/').rsplit('/').next())
                .map(|last| last.trim_end_matches(|c: char| c.is_ascii_digit()).trim_matches('-'))
                .filter(|name| !name.is_empty())
                .map(title_from_slug)
                .unwrap_or_else(|| format!("Pexels video {}", video.id));
            Some(Item {
                source: Source::Pexels,
                wallpaper_id: format!("pexels.{}-{}", slug(&name), video.id),
                title: name,
                author: video.user.and_then(|u| u.name),
                kind: ItemKind::Video,
                thumb: video.image?,
                thumb_is_file: false,
                preview_video: None,
                page: video.url,
                license: Some("Pexels License".into()),
                tags: Vec::new(),
                variants,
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
            r#"{"page":1,"per_page":24,"total_results":900,
            "next_page":"https://api.pexels.com/videos/search?page=2",
            "videos":[{"id":1234,"width":3840,"height":2160,"duration":20,
            "url":"https://www.pexels.com/video/waves-on-a-beach-1234/",
            "image":"https://images.pexels.com/videos/1234/pictures/preview-0.jpg",
            "user":{"id":1,"name":"Jane Doe","url":"https://www.pexels.com/@jane"},
            "video_files":[
              {"id":1,"quality":"sd","file_type":"video/mp4","width":640,"height":360,"link":"https://videos.pexels.com/video-files/1234/a-sd.mp4"},
              {"id":2,"quality":"uhd","file_type":"video/mp4","width":3840,"height":2160,"link":"https://videos.pexels.com/video-files/1234/a-uhd.mp4"},
              {"id":3,"quality":"hd","file_type":"video/mp4","width":1920,"height":1080,"link":"https://videos.pexels.com/video-files/1234/a-hd.mp4"}]}]}"#,
        )
        .unwrap();
        let page = convert(answer);
        assert_eq!(page.next.as_deref(), Some("2"));
        let item = &page.items[0];
        assert_eq!(item.title, "Waves On A Beach");
        assert_eq!(item.wallpaper_id, "pexels.waves-on-a-beach-1234");
        assert_eq!(item.author.as_deref(), Some("Jane Doe"));
        assert_eq!(item.variants.len(), 2, "tiny files are left out");
        assert_eq!(item.variants[item.default_variant].width, Some(1920));
        assert!(super::super::check_url(Source::Pexels, &item.variants[0].url).is_ok());
    }
}
