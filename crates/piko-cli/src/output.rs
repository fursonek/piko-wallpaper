//! Human-readable formatting.

use std::fmt::Write as _;

use piko_core::{Property, WallpaperEntry, WallpaperKind};
use piko_ipc::{PlaybackState, Status};

/// A plain text table with left-aligned columns separated by two spaces.
pub struct Table {
    headers: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(headers: &[&'static str]) -> Self {
        Self { headers: headers.to_vec(), rows: Vec::new() }
    }

    /// Adds a row. Cells are sanitized (see [`sanitize`]); missing cells are left blank.
    pub fn row<I, S>(&mut self, cells: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.rows.push(cells.into_iter().map(|c| sanitize(c.as_ref())).collect());
    }

    pub fn render(&self) -> String {
        let columns = self.headers.len();
        let mut widths: Vec<usize> = self.headers.iter().map(|h| width(h)).collect();
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate().take(columns) {
                widths[i] = widths[i].max(width(cell));
            }
        }

        let mut out = String::new();
        let header: Vec<String> = self.headers.iter().map(|h| (*h).to_owned()).collect();
        for row in std::iter::once(&header).chain(&self.rows) {
            let mut line = String::new();
            for (i, w) in widths.iter().enumerate() {
                let cell = row.get(i).map_or("", String::as_str);
                if i > 0 {
                    line.push_str("  ");
                }
                line.push_str(cell);
                line.extend(std::iter::repeat_n(' ', w - width(cell)));
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }
}

fn width(text: &str) -> usize {
    text.chars().count()
}

/// Makes untrusted text (wallpaper names come from third-party manifests) safe to print:
/// control characters, including terminal escape sequences and newlines, become spaces.
pub fn sanitize(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

pub fn kind_name(kind: WallpaperKind) -> &'static str {
    match kind {
        WallpaperKind::Image => "image",
        WallpaperKind::Video => "video",
        WallpaperKind::Shader => "shader",
        WallpaperKind::Web => "web",
        WallpaperKind::Scene => "scene",
    }
}

pub fn state_name(state: PlaybackState) -> &'static str {
    match state {
        PlaybackState::Running => "running",
        PlaybackState::Throttled => "throttled",
        PlaybackState::Paused => "paused",
        PlaybackState::Idle => "idle",
    }
}

pub fn format_status(status: &Status) -> String {
    let mut out = String::new();
    let playback = if status.paused { "paused" } else { "running" };
    let _ = writeln!(
        out,
        "Piko Wallpaper daemon {} (protocol {})",
        sanitize(&status.version),
        status.protocol
    );
    let _ = writeln!(out, "Playback: {playback}");
    out.push('\n');

    if status.monitors.is_empty() {
        out.push_str("No monitors reported.\n");
        return out;
    }
    let mut table = Table::new(&[
        "MONITOR",
        "NAME",
        "RESOLUTION",
        "POSITION",
        "REFRESH",
        "SCALE",
        "STATE",
        "WALLPAPER",
    ]);
    for m in &status.monitors {
        let name = if m.primary { format!("{} (primary)", m.name) } else { m.name.clone() };
        table.row([
            m.id.clone(),
            name,
            format!("{}x{}", m.width, m.height),
            format!("{},{}", m.x, m.y),
            format!("{} Hz", m.refresh_hz),
            format!("{:.0}%", m.scale * 100.0),
            state_name(m.state).to_owned(),
            m.wallpaper.clone().unwrap_or_else(|| "-".into()),
        ]);
    }
    out.push_str(&table.render());

    let mut failed = status.monitors.iter().filter_map(|m| Some((&m.id, m.error.as_ref()?)));
    if let Some(first) = failed.next() {
        out.push_str("\nNot shown:\n");
        for (id, error) in std::iter::once(first).chain(failed) {
            let _ = writeln!(out, "  {}: {}", sanitize(id), sanitize(error));
        }
    }
    out
}

pub fn format_list(wallpapers: &[WallpaperEntry]) -> String {
    if wallpapers.is_empty() {
        return "No wallpapers installed. Add one with `piko import <file>`.\n".into();
    }
    let mut table = Table::new(&["ID", "NAME", "TYPE", "VERSION", "AUTHOR"]);
    for w in wallpapers {
        let m = &w.manifest;
        table.row([
            m.id.as_str(),
            m.name.as_str(),
            kind_name(m.kind),
            m.version.as_str(),
            m.author.as_deref().unwrap_or("-"),
        ]);
    }
    let count = wallpapers.len();
    let noun = if count == 1 { "wallpaper" } else { "wallpapers" };
    format!("{}\n{count} {noun}\n", table.render())
}

/// A property value the way it is typed on the command line.
pub fn property_text(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Boolean(on) => if *on { "on" } else { "off" }.into(),
        toml::Value::Float(number) => number.to_string(),
        other => other.to_string(),
    }
}

/// What a property accepts, for the table and for error messages.
pub fn property_hint(property: &Property) -> String {
    match property {
        Property::Slider { min, max, .. } => format!("{min} to {max}"),
        Property::Color { .. } => "#rrggbb".into(),
        Property::Bool { .. } => "on, off".into(),
        Property::Select { options, .. } => options.join(", "),
        Property::Text { .. } => "text".into(),
    }
}

/// `properties` are name, declaration and the value in effect.
pub fn format_properties(wallpaper: &str, properties: &[(&str, &Property, toml::Value)]) -> String {
    if properties.is_empty() {
        return format!("{} has no properties.\n", sanitize(wallpaper));
    }
    let mut table = Table::new(&["NAME", "VALUE", "ALLOWED", "LABEL"]);
    for (name, property, value) in properties {
        table.row([
            (*name).to_owned(),
            property_text(value),
            property_hint(property),
            property.label().to_owned(),
        ]);
    }
    format!("{}\n\n{}", sanitize(wallpaper), table.render())
}

/// "on all monitors" / "on monitor X".
pub fn monitor_phrase(monitor: Option<&str>) -> String {
    match monitor {
        Some(id) => format!("on monitor {}", sanitize(id)),
        None => "on all monitors".into(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use piko_core::Manifest;
    use piko_ipc::MonitorStatus;

    use super::*;

    pub fn entry(id: &str, name: &str, kind: &str) -> WallpaperEntry {
        let manifest = Manifest::parse(&format!(
            "spec = 1\nid = \"{id}\"\nname = \"{name}\"\ntype = \"{kind}\"\nentry = \"x\"\n"
        ))
        .unwrap();
        WallpaperEntry { manifest, dir: "C:/lib/x".into() }
    }

    pub fn monitor(id: &str, primary: bool, wallpaper: Option<&str>) -> MonitorStatus {
        MonitorStatus {
            id: id.into(),
            name: format!("Display {id}"),
            x: if primary { 0 } else { 2560 },
            y: 0,
            width: 2560,
            height: 1440,
            refresh_hz: 144,
            scale: 1.25,
            primary,
            wallpaper: wallpaper.map(Into::into),
            fit: Default::default(),
            state: if wallpaper.is_some() { PlaybackState::Running } else { PlaybackState::Idle },
            error: None,
        }
    }

    #[test]
    fn table_aligns_columns_and_trims_trailing_space() {
        let mut table = Table::new(&["A", "LONG HEADER", "C"]);
        table.row(["wide cell", "x", ""]);
        table.row(["y", "z", "end"]);
        assert_eq!(
            table.render(),
            "A          LONG HEADER  C\n\
             wide cell  x\n\
             y          z            end\n"
        );
    }

    #[test]
    fn table_strips_control_characters() {
        let mut table = Table::new(&["NAME"]);
        table.row(["evil\x1b[31mname\nline"]);
        let text = table.render();
        assert!(!text.contains('\x1b'));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn status_layout() {
        let status = Status {
            version: "0.1.0".into(),
            protocol: 1,
            paused: false,
            monitors: vec![monitor("m1", true, Some("local.clip")), monitor("m2", false, None)],
        };
        assert_eq!(
            format_status(&status),
            "Piko Wallpaper daemon 0.1.0 (protocol 1)\n\
             Playback: running\n\
             \n\
             MONITOR  NAME                  RESOLUTION  POSITION  REFRESH  SCALE  STATE    WALLPAPER\n\
             m1       Display m1 (primary)  2560x1440   0,0       144 Hz   125%   running  local.clip\n\
             m2       Display m2            2560x1440   2560,0    144 Hz   125%   idle     -\n"
        );
    }

    #[test]
    fn status_says_why_a_wallpaper_is_missing() {
        let mut broken = monitor("m2", false, None);
        broken.error = Some("no decoder for this video".into());
        let status = Status {
            version: "0.1.0".into(),
            protocol: 1,
            paused: false,
            monitors: vec![monitor("m1", true, Some("local.clip")), broken],
        };
        assert!(
            format_status(&status).ends_with("\nNot shown:\n  m2: no decoder for this video\n")
        );
    }

    #[test]
    fn list_layout_and_empty_hint() {
        let list = format_list(&[
            entry("local.clip", "Clip", "video"),
            entry("com.example.neon", "Neon Rain", "shader"),
        ]);
        assert_eq!(
            list,
            "ID                NAME       TYPE    VERSION  AUTHOR\n\
             local.clip        Clip       video   1.0.0    -\n\
             com.example.neon  Neon Rain  shader  1.0.0    -\n\
             \n\
             2 wallpapers\n"
        );
        assert!(format_list(&[]).contains("piko import"));
    }
}
