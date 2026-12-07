//! What the pointer did lately, for shaders that react to it.

/// How many clicks a shader can see.
pub const CLICKS: usize = 8;
/// How many past cursor positions a shader can see.
pub const TRAIL: usize = 32;

/// Time stamp of entries that were never filled: long enough ago to have faded out.
const NEVER: f32 = -100_000.0;
const EMPTY: [f32; 4] = [-1.0, -1.0, NEVER, 0.0];
/// The cursor is sampled this often, so the trail covers about a second.
const TRAIL_INTERVAL: f32 = 1.0 / 30.0;

/// Recent clicks and cursor positions on one monitor, newest first. Every entry is
/// `[x, y, time, 0]`: surface pixels and the wallpaper's own clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerHistory {
    pub(crate) clicks: [[f32; 4]; CLICKS],
    pub(crate) trail: [[f32; 4]; TRAIL],
    pub(crate) pressed: bool,
    /// `false` until the first sample, so a button that was already held is not a click.
    seen: bool,
}

impl Default for PointerHistory {
    fn default() -> Self {
        Self { clicks: [EMPTY; CLICKS], trail: [EMPTY; TRAIL], pressed: false, seen: false }
    }
}

impl PointerHistory {
    /// Takes in the state of the pointer at `time`. `position` is `None` when it is unknown;
    /// `pressed` says whether the button is held on the desktop.
    pub fn record(&mut self, time: f32, position: Option<(f32, f32)>, pressed: bool) {
        let Some((x, y)) = position else {
            self.pressed = false;
            return;
        };
        if time - self.trail[0][2] >= TRAIL_INTERVAL {
            push(&mut self.trail, [x, y, time, 0.0]);
        }
        if pressed && !self.pressed && self.seen {
            push(&mut self.clicks, [x, y, time, 0.0]);
        }
        self.pressed = pressed;
        self.seen = true;
    }

    /// A made-up moment for thumbnails: the cursor at the end of a sweep across the picture
    /// and two clicks behind it, so wallpapers that react to the pointer show what they do.
    pub fn sample(width: f32, height: f32, time: f32) -> Self {
        let mut history = Self::default();
        for (index, entry) in history.trail.iter_mut().enumerate() {
            let age = index as f32 * TRAIL_INTERVAL;
            let x = width * (0.64 - 0.34 * age);
            let y = height * (0.44 + 0.2 * (age * 4.0).sin());
            *entry = [x, y, time - age, 0.0];
        }
        history.clicks[0] = [width * 0.3, height * 0.64, time - 0.5, 0.0];
        history.clicks[1] = [width * 0.78, height * 0.3, time - 1.2, 0.0];
        history
    }

    /// Where the cursor was last seen, if it has been seen.
    pub fn position(&self) -> Option<(f32, f32)> {
        (self.trail[0][2] > NEVER).then(|| (self.trail[0][0], self.trail[0][1]))
    }
}

fn push<const N: usize>(entries: &mut [[f32; 4]; N], entry: [f32; 4]) {
    entries.copy_within(..N - 1, 1);
    entries[0] = entry;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_the_button_going_down() {
        let mut history = PointerHistory::default();
        // Held before the wallpaper started: not a click.
        history.record(0.0, Some((5.0, 5.0)), true);
        history.record(0.1, Some((5.0, 5.0)), false);
        assert_eq!(history.clicks[0], EMPTY);

        history.record(1.0, Some((10.0, 20.0)), true);
        history.record(1.1, Some((30.0, 20.0)), true);
        history.record(1.2, Some((30.0, 20.0)), false);
        history.record(2.0, Some((40.0, 50.0)), true);
        assert_eq!(history.clicks[0], [40.0, 50.0, 2.0, 0.0]);
        assert_eq!(history.clicks[1], [10.0, 20.0, 1.0, 0.0]);
        assert_eq!(history.clicks[2], EMPTY);
        assert!(history.pressed);
    }

    #[test]
    fn the_trail_is_sampled_at_a_steady_rate() {
        let mut history = PointerHistory::default();
        for frame in 0..240 {
            let time = frame as f32 / 240.0;
            history.record(time, Some((frame as f32, 0.0)), false);
        }
        // One second at 240 fps leaves about 30 samples, the newest in front.
        let filled = history.trail.iter().filter(|entry| entry[2] > NEVER).count();
        assert!((26..=31).contains(&filled), "{filled}");
        assert!(history.trail[0][0] > history.trail[1][0]);
        assert_eq!(history.position().map(|(x, _)| x), Some(history.trail[0][0]));

        history.record(1.0, None, true);
        assert!(!history.pressed);
    }
}
