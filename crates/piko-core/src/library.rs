//! The on-disk wallpaper library: one directory per wallpaper, each with a `wallpaper.toml`.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::manifest::{MANIFEST_FILE, Manifest, SPEC_VERSION, WallpaperKind, is_valid_id};

/// An installed wallpaper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallpaperEntry {
    pub manifest: Manifest,
    /// Absolute path of the wallpaper directory.
    pub dir: PathBuf,
}

impl WallpaperEntry {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn entry_path(&self) -> PathBuf {
        self.dir.join(&self.manifest.entry)
    }

    pub fn preview_path(&self) -> Option<PathBuf> {
        self.manifest.preview.as_ref().map(|p| self.dir.join(p))
    }
}

/// What is known about a file that is imported from somewhere else than the user's disk,
/// such as an online source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ImportMeta {
    /// Id the wallpaper gets. Importing the same id again returns the installed wallpaper.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// Free text; by convention the page the wallpaper came from.
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Handle to a library root directory.
#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Lists every valid wallpaper, sorted by name. Broken entries are logged and skipped.
    pub fn scan(&self) -> Vec<WallpaperEntry> {
        let Ok(read_dir) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut entries: Vec<WallpaperEntry> = read_dir
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let dir = e.path();
                match Manifest::load(&dir.join(MANIFEST_FILE)) {
                    Ok(manifest) => Some(WallpaperEntry { manifest, dir }),
                    Err(err) => {
                        tracing::warn!("skipping {}: {err}", dir.display());
                        None
                    }
                }
            })
            .collect();
        entries.sort_by_key(|entry| entry.manifest.name.to_lowercase());
        entries
    }

    pub fn get(&self, id: &str) -> Option<WallpaperEntry> {
        if !is_valid_id(id) {
            return None;
        }
        let dir = self.root.join(id);
        let manifest = Manifest::load(&dir.join(MANIFEST_FILE)).ok()?;
        (manifest.id == id).then_some(WallpaperEntry { manifest, dir })
    }

    /// Imports a media file (image, video, shader, html) or a directory containing a
    /// `wallpaper.toml`. Returns the installed entry.
    pub fn import(&self, source: &Path) -> anyhow::Result<WallpaperEntry> {
        std::fs::create_dir_all(&self.root)?;
        if source.is_dir() { self.import_dir(source) } else { self.import_file(source) }
    }

    fn import_dir(&self, source: &Path) -> anyhow::Result<WallpaperEntry> {
        let manifest = Manifest::load(&source.join(MANIFEST_FILE))
            .with_context(|| format!("{} is not a wallpaper directory", source.display()))?;
        if !source.join(&manifest.entry).is_file() {
            bail!("entry file `{}` is missing", manifest.entry);
        }
        let dir = self.root.join(&manifest.id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        copy_dir(source, &dir)?;
        Ok(WallpaperEntry { manifest, dir })
    }

    fn import_file(&self, source: &Path) -> anyhow::Result<WallpaperEntry> {
        let (kind, file_name) = media_file(source)?;
        let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("wallpaper");

        // Importing the same file again returns the wallpaper that is already there.
        if let Some(existing) = self.find_imported(source, file_name) {
            return Ok(existing);
        }

        let id = self.free_id(&format!("local.{}", slugify(stem)));
        let meta = ImportMeta { id, name: stem.to_owned(), ..Default::default() };
        self.install_file(source, kind, file_name, meta, None)
    }

    /// Imports a media file under a given id and with known metadata, optionally with a
    /// separate preview image. Used for wallpapers downloaded from online sources: the id
    /// identifies the item at its source, so importing it twice yields one wallpaper.
    pub fn import_as(
        &self,
        source: &Path,
        meta: ImportMeta,
        preview: Option<&Path>,
    ) -> anyhow::Result<WallpaperEntry> {
        if let Some(existing) = self.get(&meta.id) {
            return Ok(existing);
        }
        std::fs::create_dir_all(&self.root)?;
        let (kind, file_name) = media_file(source)?;
        self.install_file(source, kind, file_name, meta, preview)
    }

    fn install_file(
        &self,
        source: &Path,
        kind: WallpaperKind,
        file_name: &str,
        meta: ImportMeta,
        preview: Option<&Path>,
    ) -> anyhow::Result<WallpaperEntry> {
        let mut manifest = Manifest {
            spec: SPEC_VERSION,
            id: meta.id,
            name: meta.name,
            version: "1.0.0".into(),
            author: meta.author,
            license: meta.license,
            description: meta.description,
            kind,
            entry: file_name.to_owned(),
            preview: (kind == WallpaperKind::Image).then(|| file_name.to_owned()),
            tags: meta.tags,
            permissions: Vec::new(),
            properties: Default::default(),
        };
        manifest.validate()?;

        let dir = self.root.join(&manifest.id);
        if dir.exists() {
            // A leftover without a valid manifest (an interrupted import).
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        let installed = (|| -> anyhow::Result<()> {
            std::fs::copy(source, dir.join(file_name))
                .with_context(|| format!("cannot copy {}", source.display()))?;
            if let Some(preview) = preview
                && let Some(ext) = preview.extension().and_then(|e| e.to_str())
                && WallpaperKind::from_extension(ext) == Some(WallpaperKind::Image)
            {
                let name = format!("preview.{}", ext.to_ascii_lowercase());
                if name != file_name && std::fs::copy(preview, dir.join(&name)).is_ok() {
                    manifest.preview = Some(name);
                }
            }
            std::fs::write(dir.join(MANIFEST_FILE), manifest.to_toml())?;
            Ok(())
        })();
        if let Err(err) = installed {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(err);
        }
        Ok(WallpaperEntry { manifest, dir })
    }

    /// Looks for a wallpaper created by an earlier import of the same file: same file name
    /// and identical bytes.
    fn find_imported(&self, source: &Path, file_name: &str) -> Option<WallpaperEntry> {
        let size = std::fs::metadata(source).ok()?.len();
        self.scan().into_iter().find(|entry| {
            entry.id().starts_with("local.")
                && entry.manifest.entry == file_name
                && std::fs::metadata(entry.entry_path()).is_ok_and(|m| m.len() == size)
                && same_contents(source, &entry.entry_path()).unwrap_or(false)
        })
    }

    pub fn remove(&self, id: &str) -> anyhow::Result<()> {
        let entry = self.get(id).with_context(|| format!("unknown wallpaper `{id}`"))?;
        std::fs::remove_dir_all(entry.dir)?;
        Ok(())
    }

    fn free_id(&self, base: &str) -> String {
        if !self.root.join(base).exists() {
            return base.to_owned();
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| !self.root.join(id).exists())
            .expect("unbounded iterator")
    }
}

/// The wallpaper kind and file name of a media file, judged by its extension.
fn media_file(source: &Path) -> anyhow::Result<(WallpaperKind, &str)> {
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let kind = WallpaperKind::from_extension(ext)
        .with_context(|| format!("unsupported file type `.{ext}`"))?;
    let file_name =
        source.file_name().and_then(|s| s.to_str()).context("file name is not valid UTF-8")?;
    Ok((kind, file_name))
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let slug: String = slug.chars().take(64).collect();
    if slug.is_empty() { "wallpaper".into() } else { slug }
}

/// Compares two files of equal length chunk by chunk, stopping at the first difference.
fn same_contents(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut buffer_a, mut buffer_b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let read = a.read(&mut buffer_a)?;
        if read == 0 {
            return Ok(true);
        }
        b.read_exact(&mut buffer_b[..read])?;
        if buffer_a[..read] != buffer_b[..read] {
            return Ok(false);
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_file_then_scan_get_remove() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("My Cool Clip!.mp4");
        std::fs::write(&src, b"x").unwrap();
        let library = Library::new(tmp.path().join("lib"));

        let first = library.import(&src).unwrap();
        assert_eq!(first.id(), "local.my-cool-clip");
        assert_eq!(first.manifest.kind, WallpaperKind::Video);
        assert!(first.entry_path().is_file());

        // The same file again is the same wallpaper; a different file of that name is new.
        assert_eq!(library.import(&src).unwrap().id(), first.id());
        std::fs::write(&src, b"y").unwrap();
        let second = library.import(&src).unwrap();
        assert_eq!(second.id(), "local.my-cool-clip-2");

        assert_eq!(library.scan().len(), 2);
        assert_eq!(library.get(first.id()).unwrap(), first);
        library.remove(first.id()).unwrap();
        assert_eq!(library.scan().len(), 1);
    }

    #[test]
    fn import_as_keeps_metadata_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let (clip, thumb) = (tmp.path().join("clip.mp4"), tmp.path().join("thumb.JPG"));
        std::fs::write(&clip, b"x").unwrap();
        std::fs::write(&thumb, b"y").unwrap();
        let library = Library::new(tmp.path().join("lib"));
        let meta = ImportMeta {
            id: "online.example.42".into(),
            name: "Rainy Street".into(),
            author: Some("Someone".into()),
            ..Default::default()
        };

        let entry = library.import_as(&clip, meta.clone(), Some(&thumb)).unwrap();
        assert_eq!(entry.id(), "online.example.42");
        assert_eq!(entry.manifest.name, "Rainy Street");
        assert_eq!(entry.manifest.author.as_deref(), Some("Someone"));
        assert_eq!(entry.manifest.preview.as_deref(), Some("preview.jpg"));
        assert!(entry.preview_path().unwrap().is_file());

        assert_eq!(library.import_as(&clip, meta, None).unwrap(), entry);
        assert_eq!(library.scan().len(), 1);

        let bad = ImportMeta { id: "Not Valid".into(), name: "x".into(), ..Default::default() };
        assert!(library.import_as(&clip, bad, None).is_err());
    }

    #[test]
    fn import_rejects_unknown_types() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("notes.txt");
        std::fs::write(&src, b"x").unwrap();
        assert!(Library::new(tmp.path().join("lib")).import(&src).is_err());
    }
}
