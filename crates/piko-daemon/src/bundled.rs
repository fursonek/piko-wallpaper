//! Wallpapers shipped inside the binary so the library is never empty on first run.

use std::collections::BTreeSet;
use std::path::Path;

use piko_core::manifest::MANIFEST_FILE;

struct Bundled {
    id: &'static str,
    manifest: &'static str,
    entry: &'static str,
    source: &'static str,
}

macro_rules! bundled {
    ($($id:literal),* $(,)?) => {
        &[$(Bundled {
            id: $id,
            manifest: include_str!(concat!("../../../examples/wallpapers/", $id, "/wallpaper.toml")),
            entry: "main.wgsl",
            source: include_str!(concat!("../../../examples/wallpapers/", $id, "/main.wgsl")),
        }),*]
    };
}

const BUNDLED: &[Bundled] = bundled![
    "piko.aurora",
    "piko.cipher",
    "piko.comet",
    "piko.contour",
    "piko.cumulus",
    "piko.dots",
    "piko.dusk",
    "piko.ember",
    "piko.fireflies",
    "piko.fireworks",
    "piko.flow",
    "piko.lantern",
    "piko.lava",
    "piko.nebula",
    "piko.needles",
    "piko.outrun",
    "piko.pond",
    "piko.prism",
    "piko.pulse",
    "piko.rain",
    "piko.ripple",
    "piko.silk",
    "piko.snowfall",
    "piko.spectrum",
    "piko.tide",
    "piko.warp",
];

/// The three wallpapers shipped before the marker file listed ids. An empty marker from that
/// version means exactly these were installed.
const FIRST_RELEASE: [&str; 3] = ["piko.aurora", "piko.flow", "piko.dusk"];

/// Installs every bundled wallpaper that has never been installed on this machine, and
/// brings the installed ones up to the version in this binary.
///
/// A marker file records the ids already offered, one per line, so wallpapers the user
/// deleted do not come back, while ones added in a newer version still arrive.
pub fn install_new(data_dir: &Path, library_root: &Path) {
    install(BUNDLED, data_dir, library_root);
}

/// `major.minor.patch` as numbers, or `None` for anything else.
fn version(manifest: &str) -> Option<[u64; 3]> {
    let version = manifest.parse::<toml::Table>().ok()?.get("version")?.as_str()?.to_owned();
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(parsed)
}

/// `true` when the wallpaper in `dir` is an older version of `wallpaper`. A wallpaper whose
/// manifest cannot be read is left alone.
fn outdated(wallpaper: &Bundled, dir: &Path) -> bool {
    let Ok(installed) = std::fs::read_to_string(dir.join(MANIFEST_FILE)) else { return false };
    match (version(&installed), version(wallpaper.manifest)) {
        (Some(installed), Some(bundled)) => installed < bundled,
        _ => false,
    }
}

fn write(wallpaper: &Bundled, dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(wallpaper.entry), wallpaper.source)?;
    std::fs::write(dir.join(MANIFEST_FILE), wallpaper.manifest)
}

fn install(bundled: &[Bundled], data_dir: &Path, library_root: &Path) {
    let marker = data_dir.join(".bundled-installed");
    let mut installed: BTreeSet<String> = match std::fs::read_to_string(&marker) {
        Ok(text) if text.trim().is_empty() => {
            FIRST_RELEASE.iter().map(|id| id.to_string()).collect()
        }
        Ok(text) => {
            text.lines().map(|line| line.trim().to_owned()).filter(|l| !l.is_empty()).collect()
        }
        Err(_) => BTreeSet::new(),
    };

    let before = installed.len();
    for wallpaper in bundled {
        let dir = library_root.join(wallpaper.id);
        if installed.contains(wallpaper.id) {
            // The thumbnail is dropped with the old manifest and rendered again on demand.
            if outdated(wallpaper, &dir) {
                match write(wallpaper, &dir) {
                    Ok(()) => tracing::info!("updated bundled wallpaper {}", wallpaper.id),
                    Err(err) => {
                        tracing::warn!("cannot update bundled wallpaper {}: {err}", wallpaper.id);
                    }
                }
            }
            continue;
        }
        match write(wallpaper, &dir) {
            Ok(()) => {
                installed.insert(wallpaper.id.to_owned());
            }
            Err(err) => tracing::warn!("cannot install bundled wallpaper {}: {err}", wallpaper.id),
        }
    }

    if installed.len() != before {
        let list: Vec<&str> = installed.iter().map(String::as_str).collect();
        if let Err(err) = std::fs::write(&marker, list.join("\n") + "\n") {
            tracing::warn!("cannot record installed wallpapers: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled(manifest: &'static str) -> [Bundled; 1] {
        [Bundled { id: "piko.test", manifest, entry: "main.wgsl", source: "// shader" }]
    }

    #[test]
    fn newer_versions_replace_installed_ones_but_deleted_stay_deleted() {
        let root = std::env::temp_dir().join(format!("piko-bundled-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let library = root.join("wallpapers");
        let manifest = library.join("piko.test").join(MANIFEST_FILE);
        let read = || std::fs::read_to_string(&manifest).unwrap();

        install(
            &bundled(
                "version = \"1.0.0\"
",
            ),
            &root,
            &library,
        );
        assert_eq!(
            read(),
            "version = \"1.0.0\"
"
        );

        // What the engine adds to an installed manifest goes away with the old version.
        std::fs::write(
            &manifest,
            "version = \"1.0.0\"
preview = \"preview.png\"
",
        )
        .unwrap();
        install(
            &bundled(
                "version = \"1.0.0\"
",
            ),
            &root,
            &library,
        );
        assert!(read().contains("preview"));
        install(
            &bundled(
                "version = \"1.10.0\"
",
            ),
            &root,
            &library,
        );
        assert_eq!(
            read(),
            "version = \"1.10.0\"
"
        );

        // Never downgraded, and not brought back once the user removed it.
        install(
            &bundled(
                "version = \"1.9.0\"
",
            ),
            &root,
            &library,
        );
        assert_eq!(
            read(),
            "version = \"1.10.0\"
"
        );
        std::fs::remove_dir_all(library.join("piko.test")).unwrap();
        install(
            &bundled(
                "version = \"2.0.0\"
",
            ),
            &root,
            &library,
        );
        assert!(!manifest.exists());

        std::fs::remove_dir_all(&root).unwrap();
    }
}
