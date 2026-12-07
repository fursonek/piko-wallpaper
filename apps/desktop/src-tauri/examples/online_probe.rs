//! Runs a live search against one source and prints what came back; optionally downloads
//! the first result. A manual check that a source still answers the way the code expects.
//!
//! `cargo run --example online_probe -- motionbgs rain [--download DIR]`

use piko_wallpaper_desktop::online::{self, Http, Query};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let source = args.first().map(String::as_str).unwrap_or("motionbgs");
    let text = args.get(1).filter(|a| !a.starts_with("--")).cloned().unwrap_or_default();
    let key = std::env::var("PIKO_PROBE_KEY").ok();
    let http = Http::default();

    let mut cursor = None;
    for page_number in 1..=2 {
        let query: Query = serde_json::from_value(serde_json::json!({
            "source": source, "text": text, "cursor": cursor, "key": key,
        }))
        .expect("known source");
        let page = online::search(&http, &query).expect("search");
        println!("page {page_number}: {} items, next = {:?}", page.items.len(), page.next);
        for item in page.items.iter().take(3) {
            println!("  {} | {} | {:?}", item.wallpaper_id, item.title, item.variants[0].url);
            println!("    thumb {}  preview {:?}", item.thumb, item.preview_video);
        }
        if page_number == 1
            && let Some(at) = args.iter().position(|a| a == "--download")
            && let Some(item) = page.items.first()
        {
            let dir = std::path::PathBuf::from(&args[at + 1]);
            let fetched = online::fetch(&http, item, item.default_variant, &dir, &mut |_, _| {})
                .expect("download");
            let size = std::fs::metadata(&fetched.file).map(|m| m.len()).unwrap_or(0);
            println!(
                "  downloaded {} ({size} bytes), preview {:?}",
                fetched.file.display(),
                fetched.preview
            );
        }
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
}
