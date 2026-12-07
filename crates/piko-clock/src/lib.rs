//! The clock drawn over the wallpaper: what it says and what it looks like.
//!
//! [`ClockText::now`] formats the current time the way the user's regional settings ask for,
//! and [`Renderer`] turns it into a transparent bitmap with a soft shadow, ready to be put
//! on screen by an overlay window.

mod shadow;
#[cfg(windows)]
mod win;

use std::time::Duration;

use piko_core::config::{Clock, ClockPosition};

#[cfg(windows)]
pub use win::{Renderer, font_families, second_and_millisecond};

#[derive(Debug, thiserror::Error)]
pub enum ClockError {
    #[error("{context}: {message}")]
    Os { context: &'static str, message: String },
}

/// The strings the clock shows at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockText {
    pub time: String,
    pub date: Option<String>,
}

/// A rendered clock: premultiplied BGRA pixels, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockFace {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// An area of the screen, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Sizes of the clock on a monitor whose usable area is `area`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// Font size of the time, in pixels.
    pub time_px: f32,
    /// Font size of the date, in pixels.
    pub date_px: f32,
    /// Distance kept from the edges of the area.
    pub margin: i32,
}

impl Metrics {
    pub fn new(config: &Clock, area: Area) -> Self {
        // Scale with the monitor, but do not let an ultrawide or portrait one blow it up.
        let base = (area.height as f32).min(area.width as f32 * 9.0 / 16.0).max(240.0);
        let time_px = (base * 0.11 * config.size).max(12.0);
        Self {
            time_px,
            date_px: (time_px * 0.2 * config.date_size).max(11.0),
            margin: (base * 0.06).round() as i32,
        }
    }
}

/// Where the top-left corner of a `width` x `height` clock goes inside `area`.
///
/// `inset` is the transparent border the bitmap has around the text (room for the shadow);
/// the text itself, not the bitmap, is what keeps the margin. `offset` then moves the clock by
/// that many percent of the area, without letting it leave the area.
pub fn place(
    position: ClockPosition,
    area: Area,
    (width, height): (u32, u32),
    margin: i32,
    inset: i32,
    offset: (f32, f32),
) -> (i32, i32) {
    use ClockPosition::*;
    let (width, height) = (width as i32, height as i32);
    let (area_w, area_h) = (area.width as i32, area.height as i32);
    let x = match position {
        TopLeft | Left | BottomLeft => margin - inset,
        Top | Center | Bottom => (area_w - width) / 2,
        TopRight | Right | BottomRight => area_w - margin - width + inset,
    };
    let y = match position {
        TopLeft | Top | TopRight => margin - inset,
        Left | Center | Right => (area_h - height) / 2,
        BottomLeft | Bottom | BottomRight => area_h - margin - height + inset,
    };
    let x = x + (area_w as f32 * offset.0 / 100.0).round() as i32;
    let y = y + (area_h as f32 * offset.1 / 100.0).round() as i32;
    let x = x.min(area_w - width + inset).max(-inset);
    let y = y.min(area_h - height + inset).max(-inset);
    (area.x + x, area.y + y)
}

/// How long until the clock shows something else, given the seconds and milliseconds of the
/// current time. A few milliseconds are added so the wake-up lands after the change.
pub fn until_next_change(config: &Clock, second: u32, millisecond: u32) -> Duration {
    let into_second = Duration::from_millis(u64::from(millisecond.min(999)));
    let to_next_second = Duration::from_secs(1) - into_second;
    let wait = if config.seconds {
        to_next_second
    } else {
        to_next_second + Duration::from_secs(u64::from(59 - second.min(59)))
    };
    wait + Duration::from_millis(15)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area { x: 100, y: 50, width: 1920, height: 1040 };

    #[test]
    fn placement_keeps_the_text_inside_the_margins() {
        let size = (400, 200);
        let still = (0.0, 0.0);
        assert_eq!(place(ClockPosition::TopLeft, AREA, size, 60, 20, still), (140, 90));
        assert_eq!(place(ClockPosition::Center, AREA, size, 60, 20, still), (100 + 760, 50 + 420));
        assert_eq!(
            place(ClockPosition::BottomRight, AREA, size, 60, 20, still),
            (100 + 1920 - 60 - 400 + 20, 50 + 1040 - 60 - 200 + 20)
        );
    }

    #[test]
    fn offset_moves_the_clock_but_keeps_it_on_the_monitor() {
        let size = (400, 200);
        assert_eq!(
            place(ClockPosition::TopLeft, AREA, size, 60, 20, (10.0, 5.0)),
            (140 + 192, 90 + 52)
        );
        assert_eq!(
            place(ClockPosition::BottomLeft, AREA, size, 60, 20, (-50.0, 50.0)),
            (100 - 20, 50 + 1040 - 200 + 20)
        );
    }

    #[test]
    fn metrics_grow_with_size_and_ignore_ultrawide_width() {
        let small = Metrics::new(&Clock { size: 0.7, ..Default::default() }, AREA);
        let large = Metrics::new(&Clock { size: 1.5, ..Default::default() }, AREA);
        assert!(large.time_px > small.time_px * 2.0);
        let ultrawide = Area { width: 5120, ..AREA };
        assert_eq!(Metrics::new(&Clock { size: 0.7, ..Default::default() }, ultrawide), small);
        let big_date = Metrics::new(&Clock { date_size: 2.0, ..Default::default() }, AREA);
        assert_eq!(big_date.date_px, Metrics::new(&Clock::default(), AREA).date_px * 2.0);
    }

    #[test]
    fn next_change_is_the_next_second_or_minute() {
        let with_seconds = Clock { seconds: true, ..Default::default() };
        assert_eq!(until_next_change(&with_seconds, 10, 250), Duration::from_millis(765));
        let without = Clock::default();
        assert_eq!(until_next_change(&without, 58, 0), Duration::from_millis(2015));
        assert_eq!(until_next_change(&without, 0, 500), Duration::from_millis(59_515));
    }
}
