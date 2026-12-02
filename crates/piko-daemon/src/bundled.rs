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
    "piko.contour",
    "piko.cumulus",
    "piko.dusk",
    "piko.ember",
    "piko.fireflies",
    "piko.flow",
    "piko.lava",
    "piko.nebula",
    "piko.outrun",
    "piko.prism",
    "piko.rain",
    "piko.ripple",
    "piko.silk",
    "piko.snowfall",
    "piko.tide",
    "piko.warp",
];

/// The three wallpapers shipped before the marker file listed ids. An empty marker from that
/// version means exactly these were installed.
const FIRST_RELEASE: [&str; 3] = ["piko.aurora", "piko.flow", "piko.dusk"];

/// Installs every bundled wallpaper that has never been installed on this machine.
///
/// A marker file records the ids already offered, one per line, so wallpapers the user
/// deleted do not come back, while ones added in a newer version still arrive.
pub fn install_new(data_dir: &Path, library_root: &Path) {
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
    for wallpaper in BUNDLED {
        if installed.contains(wallpaper.id) {
            continue;
        }
        let dir = library_root.join(wallpaper.id);
        let result = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join(wallpaper.entry), wallpaper.source))
            .and_then(|()| std::fs::write(dir.join(MANIFEST_FILE), wallpaper.manifest));
        match result {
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
