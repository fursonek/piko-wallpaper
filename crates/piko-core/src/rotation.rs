//! Changing the wallpaper without the user: a playlist on a timer, or a schedule by time of
//! day.

use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RotationMode {
    /// The wallpaper stays until the user changes it.
    #[default]
    Off,
    /// Move to the next wallpaper of the playlist every [`Rotation::interval_minutes`].
    Playlist,
    /// Show the wallpaper the schedule names for the current time of day.
    Schedule,
}

/// One line of the schedule: from this time of day on, show this wallpaper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleEntry {
    /// Local time as `HH:MM`, 24-hour.
    pub at: String,
    pub wallpaper: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rotation {
    pub mode: RotationMode,
    /// Ids of the wallpapers in the playlist, in order. Empty means the whole library.
    pub wallpapers: Vec<String>,
    /// `1..=1440`.
    pub interval_minutes: u32,
    /// Pick the next wallpaper at random instead of in order.
    pub shuffle: bool,
    /// Sorted by time. An entry holds until the next one, the last one over midnight.
    pub schedule: Vec<ScheduleEntry>,
}

impl Default for Rotation {
    fn default() -> Self {
        Self {
            mode: RotationMode::Off,
            wallpapers: Vec::new(),
            interval_minutes: 30,
            shuffle: false,
            schedule: Vec::new(),
        }
    }
}

/// Minutes since midnight for `HH:MM` (also `H:MM`).
pub fn parse_time(text: &str) -> Option<u32> {
    let (hours, minutes) = text.trim().split_once(':')?;
    if hours.is_empty() || hours.len() > 2 || minutes.len() != 2 {
        return None;
    }
    let hours: u32 = hours.parse().ok()?;
    let minutes: u32 = minutes.parse().ok()?;
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

impl Rotation {
    /// Brings what a client or a hand-edited file holds into a shape the engine can rely on.
    pub fn sanitized(mut self) -> Self {
        self.interval_minutes = self.interval_minutes.clamp(1, 24 * 60);
        let mut seen = std::collections::HashSet::new();
        self.wallpapers.retain(|id| !id.is_empty() && seen.insert(id.clone()));

        let mut schedule: Vec<(u32, ScheduleEntry)> = self
            .schedule
            .into_iter()
            .filter(|entry| !entry.wallpaper.is_empty())
            .filter_map(|entry| Some((parse_time(&entry.at)?, entry)))
            .collect();
        schedule.sort_by_key(|(minutes, _)| *minutes);
        // Two entries for the same minute: the later one in the list wins.
        schedule.reverse();
        schedule.dedup_by_key(|(minutes, _)| *minutes);
        schedule.reverse();
        self.schedule = schedule
            .into_iter()
            .map(|(minutes, entry)| ScheduleEntry {
                at: format!("{:02}:{:02}", minutes / 60, minutes % 60),
                wallpaper: entry.wallpaper,
            })
            .collect();
        self
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(u64::from(self.interval_minutes.clamp(1, 24 * 60)) * 60)
    }

    /// The wallpaper that follows `current` in the playlist. `available` are the wallpapers
    /// that can be shown right now; `seed` decides the pick when shuffling. `None` when there
    /// is nothing else to show.
    pub fn next(&self, current: Option<&str>, available: &[String], seed: u64) -> Option<String> {
        let candidates: Vec<&String> = if self.wallpapers.is_empty() {
            available.iter().collect()
        } else {
            self.wallpapers.iter().filter(|id| available.contains(id)).collect()
        };
        let position = current.and_then(|id| candidates.iter().position(|c| c.as_str() == id));
        if self.shuffle {
            let others: Vec<&String> =
                candidates.iter().copied().filter(|c| Some(c.as_str()) != current).collect();
            if others.is_empty() {
                return None;
            }
            return Some(others[(seed % others.len() as u64) as usize].clone());
        }
        match position {
            Some(_) if candidates.len() < 2 => None,
            Some(at) => Some(candidates[(at + 1) % candidates.len()].clone()),
            None => candidates.first().map(|id| (*id).clone()),
        }
    }

    /// The schedule entry in effect at `minutes` past local midnight.
    pub fn scheduled(&self, minutes: u32) -> Option<&ScheduleEntry> {
        let at = |entry: &&ScheduleEntry| parse_time(&entry.at);
        let timed = || self.schedule.iter().filter(|entry| at(entry).is_some());
        timed()
            .filter(|entry| at(entry) <= Some(minutes))
            .max_by_key(at)
            // Before the first entry of the day, the last one of yesterday still holds.
            .or_else(|| timed().max_by_key(at))
    }

    /// Forgets a wallpaper that left the library.
    pub fn forget(&mut self, wallpaper: &str) {
        self.wallpapers.retain(|id| id != wallpaper);
        self.schedule.retain(|entry| entry.wallpaper != wallpaper);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn entry(at: &str, wallpaper: &str) -> ScheduleEntry {
        ScheduleEntry { at: at.into(), wallpaper: wallpaper.into() }
    }

    #[test]
    fn times_are_read_strictly() {
        assert_eq!(parse_time("00:00"), Some(0));
        assert_eq!(parse_time("7:05"), Some(425));
        assert_eq!(parse_time(" 23:59 "), Some(1439));
        for bad in ["24:00", "12:60", "12", "12:5", "ab:cd", "", "-1:00", "123:00"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn playlist_goes_round_in_order() {
        let rotation = Rotation { wallpapers: ids(&["a", "b", "gone", "c"]), ..Default::default() };
        let available = ids(&["c", "b", "a", "x"]);
        assert_eq!(rotation.next(Some("a"), &available, 0).as_deref(), Some("b"));
        assert_eq!(rotation.next(Some("b"), &available, 0).as_deref(), Some("c"));
        assert_eq!(rotation.next(Some("c"), &available, 0).as_deref(), Some("a"));
        // Showing something outside the playlist, or nothing: start at the top.
        assert_eq!(rotation.next(Some("x"), &available, 0).as_deref(), Some("a"));
        assert_eq!(rotation.next(None, &available, 0).as_deref(), Some("a"));
        assert_eq!(rotation.next(Some("a"), &ids(&["a"]), 0), None);
        assert_eq!(rotation.next(Some("a"), &[], 0), None);
    }

    #[test]
    fn empty_playlist_means_the_whole_library() {
        let rotation = Rotation::default();
        let available = ids(&["a", "b"]);
        assert_eq!(rotation.next(Some("b"), &available, 0).as_deref(), Some("a"));
    }

    #[test]
    fn shuffle_never_repeats_the_current_one() {
        let rotation = Rotation { shuffle: true, ..Default::default() };
        let available = ids(&["a", "b", "c"]);
        for seed in 0..20 {
            let next = rotation.next(Some("b"), &available, seed).unwrap();
            assert_ne!(next, "b");
        }
        assert_eq!(rotation.next(Some("a"), &ids(&["a"]), 3), None);
    }

    #[test]
    fn schedule_holds_until_the_next_entry() {
        let rotation = Rotation {
            schedule: vec![entry("07:00", "day"), entry("19:30", "night")],
            ..Default::default()
        };
        let at = |time: &str| {
            rotation.scheduled(parse_time(time).unwrap()).map(|entry| entry.wallpaper.as_str())
        };
        assert_eq!(at("07:00"), Some("day"));
        assert_eq!(at("19:29"), Some("day"));
        assert_eq!(at("19:30"), Some("night"));
        assert_eq!(at("03:00"), Some("night"), "over midnight");
        assert_eq!(Rotation::default().scheduled(600), None);
    }

    #[test]
    fn sanitizing_sorts_and_drops_what_cannot_be_used() {
        let rotation = Rotation {
            interval_minutes: 0,
            wallpapers: ids(&["a", "", "a", "b"]),
            schedule: vec![
                entry("19:00", "night"),
                entry("soon", "x"),
                entry("7:00", "old"),
                entry("07:00", "day"),
                entry("09:00", ""),
            ],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(rotation.interval_minutes, 1);
        assert_eq!(rotation.wallpapers, ids(&["a", "b"]));
        assert_eq!(rotation.schedule, vec![entry("07:00", "day"), entry("19:00", "night")]);
    }

    #[test]
    fn forgetting_a_wallpaper_takes_it_out_everywhere() {
        let mut rotation = Rotation {
            wallpapers: ids(&["a", "b"]),
            schedule: vec![entry("07:00", "a"), entry("19:00", "b")],
            ..Default::default()
        };
        rotation.forget("a");
        assert_eq!(rotation.wallpapers, ids(&["b"]));
        assert_eq!(rotation.schedule, vec![entry("19:00", "b")]);
    }
}
