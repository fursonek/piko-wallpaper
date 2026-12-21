//! The `wallpaper.toml` manifest (format spec version 1).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Highest manifest spec version this build understands.
pub const SPEC_VERSION: u32 = 1;
/// File name of the manifest inside a wallpaper directory or `.piko` package.
pub const MANIFEST_FILE: &str = "wallpaper.toml";

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("cannot read manifest: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid manifest: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("manifest spec {found} is newer than supported spec {SPEC_VERSION}")]
    UnsupportedSpec { found: u32 },
    #[error("invalid manifest: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperKind {
    Image,
    Video,
    Shader,
    Web,
    Scene,
}

impl WallpaperKind {
    /// Guess the wallpaper kind from a file extension (without the dot).
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => Some(Self::Image),
            "mp4" | "webm" | "mkv" | "mov" | "m4v" | "avi" | "wmv" => Some(Self::Video),
            "wgsl" | "glsl" | "frag" => Some(Self::Shader),
            "html" | "htm" => Some(Self::Web),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    Audio,
    Network,
    SystemInfo,
}

/// A user-tweakable property declared by a wallpaper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Property {
    Slider {
        label: String,
        min: f64,
        max: f64,
        default: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
    },
    Color {
        label: String,
        /// `#rrggbb` hex string.
        default: String,
    },
    Bool {
        label: String,
        default: bool,
    },
    Select {
        label: String,
        options: Vec<String>,
        default: String,
    },
    Text {
        label: String,
        #[serde(default)]
        default: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub spec: u32,
    /// Globally unique id: lowercase letters, digits, `.`, `-` and `_`.
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub kind: WallpaperKind,
    /// Entry file, relative to the wallpaper directory.
    pub entry: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<Permission>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, Property>,
}

fn default_version() -> String {
    "1.0.0".to_owned()
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let manifest: Self = toml::from_str(text)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn load(path: &Path) -> Result<Self, ManifestError> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("manifest is always serializable")
    }

    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.spec == 0 || self.spec > SPEC_VERSION {
            return Err(ManifestError::UnsupportedSpec { found: self.spec });
        }
        if !is_valid_id(&self.id) {
            return Err(ManifestError::Invalid(format!(
                "id `{}` must be 1-128 chars of [a-z0-9._-]",
                self.id
            )));
        }
        if self.name.trim().is_empty() {
            return Err(ManifestError::Invalid("name must not be empty".into()));
        }
        for (field, value) in [("entry", Some(&self.entry)), ("preview", self.preview.as_ref())] {
            if let Some(value) = value
                && !is_safe_relative_path(value)
            {
                return Err(ManifestError::Invalid(format!(
                    "{field} `{value}` must be a relative path inside the wallpaper"
                )));
            }
        }
        Ok(())
    }
}

pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
        // Ids are folder names, and Windows drops a dot at the end of one.
        && !id.starts_with('.')
        && !id.ends_with('.')
        && !id.contains("..")
}

/// Rejects absolute paths and anything that could escape the wallpaper directory.
pub fn is_safe_relative_path(path: &str) -> bool {
    use std::path::Component;
    !path.is_empty()
        && !path.contains(':')
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"
spec = 1
id = "com.example.neon-rain"
name = "Neon Rain"
type = "shader"
entry = "main.wgsl"
permissions = ["audio"]

[properties.speed]
type = "slider"
label = "Speed"
min = 0.1
max = 3.0
default = 1.0

[properties.tint]
type = "color"
label = "Tint"
default = "#ff00aa"
"##;

    #[test]
    fn parses_and_roundtrips() {
        let manifest = Manifest::parse(SAMPLE).unwrap();
        assert_eq!(manifest.kind, WallpaperKind::Shader);
        assert_eq!(manifest.permissions, vec![Permission::Audio]);
        assert_eq!(manifest.properties.len(), 2);
        assert_eq!(Manifest::parse(&manifest.to_toml()).unwrap(), manifest);
    }

    #[test]
    fn rejects_escaping_paths_and_bad_ids() {
        assert!(Manifest::parse(&SAMPLE.replace("main.wgsl", "../evil.wgsl")).is_err());
        assert!(Manifest::parse(&SAMPLE.replace("main.wgsl", "C:/evil.wgsl")).is_err());
        assert!(Manifest::parse(&SAMPLE.replace("com.example.neon-rain", "Bad Id")).is_err());
        assert!(Manifest::parse(&SAMPLE.replace("neon-rain", "neon-rain.")).is_err());
        assert!(Manifest::parse(&SAMPLE.replace("spec = 1", "spec = 99")).is_err());
    }
}
