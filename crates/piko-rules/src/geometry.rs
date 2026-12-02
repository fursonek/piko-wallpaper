//! Integer rectangle math used for occlusion checks. Platform independent so it can be tested
//! everywhere; the Windows probe feeds it window and monitor rectangles.

use serde::{Deserialize, Serialize};

/// A rectangle in virtual-screen pixels; `right`/`bottom` are exclusive (like Win32 `RECT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub const fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// `self` fully contains `other`. An empty `other` is contained by anything.
    pub const fn contains(&self, other: &Rect) -> bool {
        other.is_empty()
            || (self.left <= other.left
                && self.top <= other.top
                && self.right >= other.right
                && self.bottom >= other.bottom)
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        !self.intersection(other).is_empty()
    }

    pub fn intersection(&self, other: &Rect) -> Rect {
        Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

impl From<(i32, i32, i32, i32)> for Rect {
    fn from((left, top, right, bottom): (i32, i32, i32, i32)) -> Self {
        Self { left, top, right, bottom }
    }
}

/// The part of an area that is still visible, as a set of disjoint rectangles.
///
/// Start with a monitor's work area and [`subtract`](Self::subtract) every opaque window; when
/// nothing (or only slivers) remains, the monitor is covered. This also catches several windows
/// that together cover the monitor, e.g. two windows snapped side by side.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Region {
    parts: Vec<Rect>,
}

impl Region {
    pub fn new(area: Rect) -> Self {
        let parts = if area.is_empty() { Vec::new() } else { vec![area] };
        Self { parts }
    }

    pub fn parts(&self) -> &[Rect] {
        &self.parts
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// True when every remaining part is at most `tolerance` pixels wide or tall, i.e. at most
    /// thin slivers (rounding gaps between snapped windows) are left.
    pub fn is_covered(&self, tolerance: i32) -> bool {
        self.parts.iter().all(|part| part.width() <= tolerance || part.height() <= tolerance)
    }

    /// Removes `cut` from the region.
    pub fn subtract(&mut self, cut: Rect) {
        if cut.is_empty() || !self.parts.iter().any(|part| part.intersects(&cut)) {
            return;
        }
        let mut next = Vec::with_capacity(self.parts.len() + 3);
        for part in self.parts.drain(..) {
            let hit = part.intersection(&cut);
            if hit.is_empty() {
                next.push(part);
                continue;
            }
            // Up to four pieces: full-width bands above and below, side pieces in between.
            let pieces = [
                Rect::new(part.left, part.top, part.right, hit.top),
                Rect::new(part.left, hit.bottom, part.right, part.bottom),
                Rect::new(part.left, hit.top, hit.left, hit.bottom),
                Rect::new(hit.right, hit.top, part.right, hit.bottom),
            ];
            next.extend(pieces.into_iter().filter(|piece| !piece.is_empty()));
        }
        self.parts = next;
    }

    /// Total remaining area in pixels.
    pub fn area(&self) -> i64 {
        self.parts.iter().map(|part| i64::from(part.width()) * i64::from(part.height())).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    #[test]
    fn contains_and_intersects() {
        assert!(SCREEN.contains(&Rect::new(0, 0, 1920, 1080)));
        assert!(Rect::new(-8, -8, 1928, 1088).contains(&SCREEN));
        assert!(!Rect::new(0, 0, 1919, 1080).contains(&SCREEN));
        assert!(SCREEN.contains(&Rect::default()));
        assert!(SCREEN.intersects(&Rect::new(1900, 1000, 3000, 2000)));
        assert!(
            !SCREEN.intersects(&Rect::new(1920, 0, 3840, 1080)),
            "touching edges do not intersect"
        );
        assert_eq!(Rect::from((1, 2, 3, 4)), Rect::new(1, 2, 3, 4));
    }

    #[test]
    fn subtract_everything_leaves_nothing() {
        let mut region = Region::new(SCREEN);
        region.subtract(Rect::new(-10, -10, 4000, 4000));
        assert!(region.is_empty());
        assert!(region.is_covered(0));
    }

    #[test]
    fn subtract_hole_leaves_four_parts_with_right_area() {
        let mut region = Region::new(SCREEN);
        region.subtract(Rect::new(100, 100, 200, 200));
        assert_eq!(region.parts().len(), 4);
        assert_eq!(region.area(), 1920 * 1080 - 100 * 100);
        assert!(!region.is_covered(2));
    }

    #[test]
    fn snapped_halves_cover_the_screen() {
        let mut region = Region::new(SCREEN);
        region.subtract(Rect::new(0, 0, 960, 1080));
        assert!(!region.is_covered(2));
        region.subtract(Rect::new(960, 0, 1920, 1080));
        assert!(region.is_empty());
    }

    #[test]
    fn four_quadrants_with_tiny_gap_count_as_covered_within_tolerance() {
        let mut region = Region::new(SCREEN);
        region.subtract(Rect::new(0, 0, 959, 540));
        region.subtract(Rect::new(960, 0, 1920, 540));
        region.subtract(Rect::new(0, 540, 960, 1080));
        region.subtract(Rect::new(960, 540, 1920, 1080));
        assert!(!region.is_empty());
        assert!(region.is_covered(2));
        assert!(!region.is_covered(0));
        assert_eq!(region.area(), 540);
    }

    #[test]
    fn disjoint_cut_is_ignored() {
        let mut region = Region::new(SCREEN);
        region.subtract(Rect::new(1920, 0, 3840, 1080));
        region.subtract(Rect::new(10, 10, 10, 500));
        assert_eq!(region.parts(), &[SCREEN]);
    }

    #[test]
    fn empty_area_is_covered() {
        assert!(Region::new(Rect::new(5, 5, 5, 5)).is_empty());
    }
}
