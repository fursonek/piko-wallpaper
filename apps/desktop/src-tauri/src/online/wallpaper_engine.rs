//! Wallpapers the user already has through Wallpaper Engine.
//!
//! Nothing is downloaded: Steam keeps every subscribed Workshop item in a folder of its own,
//! with a `project.json` describing it, and this source only reads those folders. Video
//! wallpapers can be brought into the library; scene, web and application wallpapers use
//! Wallpaper Engine's own formats and are counted but not offered.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Item, ItemKind, Page, Source, Variant};

/// Steam's id of Wallpaper Engine.
const APP_ID: &str = "431960";
const PAGE_SIZE: usize = 48;

#[derive(Deserialize)]
struct Project {
    #[serde(default)]
    title: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    file: String,
    preview: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

/// Where Steam says it is installed, which it can be on any drive.
#[cfg(windows)]
fn steam_install() -> Option<PathBuf> {
    let key = windows_registry::CURRENT_USER.open(r"Software\Valve\Steam").ok()?;
    // Written with forward slashes.
    Some(PathBuf::from(key.get_string("SteamPath").ok()?.replace('/', "\\")))
}

#[cfg(not(windows))]
fn steam_install() -> Option<PathBuf> {
    None
}

/// Steam library folders: where Steam is installed plus every library listed in
/// `libraryfolders.vdf`.
fn steam_libraries() -> Vec<PathBuf> {
    let usual = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| PathBuf::from(dir).join("Steam"));
    let roots: Vec<PathBuf> = usual.chain(steam_install()).collect();
    let mut libraries = roots.clone();
    for root in roots {
        let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        else {
            continue;
        };
        // Lines look like `"path"		"D:\\SteamLibrary"`.
        for line in text.lines() {
            let mut parts = line.split('"');
            if parts.nth(1) == Some("path")
                && let Some(path) = parts.nth(1)
            {
                libraries.push(PathBuf::from(path.replace("\\\\", "\\")));
            }
        }
    }
    distinct(libraries)
}

/// The folders that exist, each once: the same one is often spelled in several ways.
fn distinct(folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    folders
        .into_iter()
        .filter(|folder| folder.canonicalize().is_ok_and(|real| seen.insert(real)))
        .collect()
}

/// Folders that hold one wallpaper per subfolder. `PIKO_WE_CONTENT_DIR` replaces the search
/// (used by tests and by people with an unusual setup).
pub fn content_dirs() -> Vec<PathBuf> {
    if let Some(dir) = std::env::var_os("PIKO_WE_CONTENT_DIR") {
        return vec![PathBuf::from(dir)];
    }
    steam_libraries()
        .into_iter()
        .flat_map(|library| {
            let apps = library.join("steamapps");
            let own = apps.join("common").join("wallpaper_engine").join("projects");
            [
                apps.join("workshop").join("content").join(APP_ID),
                own.join("myprojects"),
                own.join("defaultprojects"),
            ]
        })
        .filter(|dir| dir.is_dir())
        .collect()
}

/// Accepts a path only if it is a file inside one of the content folders. Paths come back
/// from the webview, so they are not trusted to still point where a search put them.
pub fn checked_path(path: &str) -> Result<PathBuf, String> {
    let file = Path::new(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
    let inside = content_dirs()
        .iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .any(|dir| file.starts_with(dir));
    if inside && file.is_file() {
        Ok(file)
    } else {
        Err(format!("{path} is not a Wallpaper Engine file"))
    }
}

fn read(dir: &Path) -> Option<Result<Item, ()>> {
    let text = std::fs::read_to_string(dir.join("project.json")).ok()?;
    let project: Project = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let folder = dir.file_name()?.to_str()?;
    let file = dir.join(&project.file);
    let playable = project.kind.eq_ignore_ascii_case("video")
        && !project.file.is_empty()
        && !project.file.contains("..")
        && file.is_file()
        && file.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
            ["mp4", "webm", "mov", "m4v", "mkv", "avi", "wmv"]
                .contains(&ext.to_ascii_lowercase().as_str())
        });
    if !playable {
        return Some(Err(()));
    }
    let preview = project
        .preview
        .filter(|name| !name.contains(".."))
        .map(|name| dir.join(name))
        .filter(|path| path.is_file());
    let title = if project.title.trim().is_empty() { folder } else { project.title.trim() };
    let numeric = folder.bytes().all(|b| b.is_ascii_digit());
    Some(Ok(Item {
        source: Source::WallpaperEngine,
        wallpaper_id: format!("we.{}", super::slug(folder)),
        title: title.to_owned(),
        author: None,
        kind: ItemKind::Video,
        thumb: preview.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        thumb_is_file: true,
        preview_video: None,
        page: numeric
            .then(|| format!("https://steamcommunity.com/sharedfiles/filedetails/?id={folder}")),
        license: None,
        tags: project.tags,
        variants: vec![Variant {
            label: "Video".into(),
            url: file.to_string_lossy().into_owned(),
            width: None,
            height: None,
        }],
        default_variant: 0,
    }))
}

pub fn search(text: &str, cursor: Option<&str>) -> Page {
    let needle = text.to_lowercase();
    let mut unsupported = 0;
    let mut items: Vec<Item> = content_dirs()
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| read(&entry.path()))
        .filter_map(|item| item.inspect_err(|()| unsupported += 1).ok())
        .filter(|item| {
            needle.is_empty()
                || item.title.to_lowercase().contains(&needle)
                || item.tags.iter().any(|tag| tag.to_lowercase().contains(&needle))
        })
        .collect();
    items.sort_by_key(|item| item.title.to_lowercase());
    items.dedup_by(|a, b| a.wallpaper_id == b.wallpaper_id);

    let start = cursor.and_then(|c| c.parse::<usize>().ok()).unwrap_or(0).min(items.len());
    let end = (start + PAGE_SIZE).min(items.len());
    let next = (end < items.len()).then(|| end.to_string());
    Page { items: items.drain(start..end).collect(), next, unsupported }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_spelled_in_several_ways_counts_once() {
        let dir = std::env::temp_dir().join(format!("piko-steam-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("steamapps")).unwrap();
        let folders = vec![dir.clone(), dir.join("steamapps").join(".."), dir.join("missing")];
        assert_eq!(distinct(folders), [dir.as_path()]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
