//! Source/destination rectangles for the [`FitMode`]s.

use piko_core::FitMode;

/// Where a video frame goes: the part of the source to show (normalised `0.0..=1.0`
/// coordinates) and the destination rectangle in target pixels. Everything outside `dst` is
/// letterbox (black).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitRects {
    /// `[left, top, right, bottom]` in normalised source coordinates.
    pub src: [f32; 4],
    /// `[left, top, right, bottom]` in target pixels (right/bottom exclusive).
    pub dst: [i32; 4],
}

impl FitRects {
    /// Whether `dst` covers the whole `width` × `height` target (no letterbox).
    pub fn covers(&self, width: u32, height: u32) -> bool {
        self.dst == [0, 0, width as i32, height as i32]
    }
}

/// Computes how a `video` sized frame (display size in pixels) is placed in a `target` sized
/// surface. Zero sizes produce a full-surface mapping so callers never divide by zero.
pub fn compute(video: (u32, u32), target: (u32, u32), mode: FitMode) -> FitRects {
    let (vw, vh) = (video.0.max(1) as f64, video.1.max(1) as f64);
    let (tw, th) = (target.0, target.1);
    let full_dst = [0, 0, tw as i32, th as i32];
    let full_src = [0.0, 0.0, 1.0, 1.0];
    if tw == 0 || th == 0 {
        return FitRects { src: full_src, dst: full_dst };
    }
    let (twf, thf) = (tw as f64, th as f64);
    match mode {
        FitMode::Stretch => FitRects { src: full_src, dst: full_dst },
        FitMode::Cover => {
            let scale = (twf / vw).max(thf / vh);
            // Fraction of the source visible along each axis.
            let fx = (twf / (vw * scale)).min(1.0);
            let fy = (thf / (vh * scale)).min(1.0);
            FitRects { src: centered_src(fx, fy), dst: full_dst }
        }
        FitMode::Contain => {
            let scale = (twf / vw).min(thf / vh);
            let w = (vw * scale).round().clamp(1.0, twf) as u32;
            let h = (vh * scale).round().clamp(1.0, thf) as u32;
            FitRects { src: full_src, dst: centered_dst(w, h, tw, th) }
        }
        FitMode::Center => {
            // 1:1 pixels; crop the source where it is larger than the target.
            let fx = (twf / vw).min(1.0);
            let fy = (thf / vh).min(1.0);
            let w = (vw as u32).min(tw);
            let h = (vh as u32).min(th);
            FitRects { src: centered_src(fx, fy), dst: centered_dst(w, h, tw, th) }
        }
    }
}

/// The smallest buffer that, stretched over a `target` sized window, shows the video as sharply
/// as a buffer the size of the window would: where the video is scaled up, the scaling is
/// left to the compositor, which stretches the buffer anyway. Never larger than `target`.
pub fn buffer_size(video: (u32, u32), target: (u32, u32), mode: FitMode) -> (u32, u32) {
    let rects = compute(video, target, mode);
    // Video pixels per window pixel along one axis, at most 1.
    let ratio = |source: f32, (from, to): (i32, i32), video: u32| {
        let shown = f64::from(source) * f64::from(video.max(1));
        (shown / f64::from((to - from).max(1))).min(1.0)
    };
    let kx = ratio(rects.src[2] - rects.src[0], (rects.dst[0], rects.dst[2]), video.0);
    let ky = ratio(rects.src[3] - rects.src[1], (rects.dst[1], rects.dst[3]), video.1);
    let scaled = |size: u32, k: f64| ((f64::from(size) * k).round() as u32).clamp(1, size.max(1));
    (scaled(target.0, kx), scaled(target.1, ky))
}

fn centered_src(fx: f64, fy: f64) -> [f32; 4] {
    let x0 = (1.0 - fx) / 2.0;
    let y0 = (1.0 - fy) / 2.0;
    [x0 as f32, y0 as f32, (x0 + fx) as f32, (y0 + fy) as f32]
}

fn centered_dst(w: u32, h: u32, tw: u32, th: u32) -> [i32; 4] {
    let x0 = ((tw - w) / 2) as i32;
    let y0 = ((th - h) / 2) as i32;
    [x0, y0, x0 + w as i32, y0 + h as i32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn stretch_is_full() {
        let r = compute((1920, 1080), (1000, 1000), FitMode::Stretch);
        assert_eq!(r.src, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(r.dst, [0, 0, 1000, 1000]);
    }

    #[test]
    fn same_aspect_is_full_in_all_scaling_modes() {
        for mode in [FitMode::Cover, FitMode::Contain, FitMode::Stretch] {
            let r = compute((1920, 1080), (3840, 2160), mode);
            assert!(approx(r.src, [0.0, 0.0, 1.0, 1.0]), "{mode:?}");
            assert!(r.covers(3840, 2160), "{mode:?}");
        }
    }

    #[test]
    fn cover_crops_sides_of_wide_video() {
        // 16:9 video on a 4:3 screen: crop left and right.
        let r = compute((1600, 900), (1200, 900), FitMode::Cover);
        assert!(r.covers(1200, 900));
        assert!(approx(r.src, [0.125, 0.0, 0.875, 1.0]), "{:?}", r.src);
    }

    #[test]
    fn cover_crops_top_and_bottom_of_tall_video() {
        let r = compute((1000, 2000), (1000, 1000), FitMode::Cover);
        assert!(approx(r.src, [0.0, 0.25, 1.0, 0.75]), "{:?}", r.src);
    }

    #[test]
    fn contain_letterboxes() {
        // 16:9 video on a 4:3 screen: bars top and bottom.
        let r = compute((1600, 900), (1200, 900), FitMode::Contain);
        assert_eq!(r.src, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(r.dst, [0, 112, 1200, 787]);
        // Tall video: bars left and right.
        let r = compute((1080, 1920), (1920, 1080), FitMode::Contain);
        assert_eq!(r.dst, [656, 0, 1264, 1080]);
    }

    #[test]
    fn center_small_video_is_unscaled() {
        let r = compute((640, 360), (1920, 1080), FitMode::Center);
        assert_eq!(r.src, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(r.dst, [640, 360, 1280, 720]);
    }

    #[test]
    fn center_large_video_is_cropped() {
        let r = compute((3840, 2160), (1920, 1080), FitMode::Center);
        assert!(r.covers(1920, 1080));
        assert!(approx(r.src, [0.25, 0.25, 0.75, 0.75]), "{:?}", r.src);
        // Wider than the target but shorter: crop horizontally, bars vertically.
        let r = compute((4000, 500), (2000, 1000), FitMode::Center);
        assert_eq!(r.dst, [0, 250, 2000, 750]);
        assert!(approx(r.src, [0.25, 0.0, 0.75, 1.0]), "{:?}", r.src);
    }

    #[test]
    fn buffer_is_no_larger_than_the_video_shown() {
        // A 1080p video on a 1440p monitor needs no more than 1080p.
        for mode in [FitMode::Cover, FitMode::Contain, FitMode::Stretch] {
            assert_eq!(buffer_size((1920, 1080), (2560, 1440), mode), (1920, 1080), "{mode:?}");
        }
        // Scaled down or shown one to one: the window's size.
        assert_eq!(buffer_size((3840, 2160), (2560, 1440), FitMode::Cover), (2560, 1440));
        assert_eq!(buffer_size((640, 360), (1920, 1080), FitMode::Center), (1920, 1080));
        // Cover crops a 4:3 video on 16:9: its full width is shown across the window.
        assert_eq!(buffer_size((1440, 1080), (2560, 1440), FitMode::Cover), (1440, 810));
        // Contain keeps bars: the video's height fills the window's.
        assert_eq!(buffer_size((1440, 1080), (2560, 1440), FitMode::Contain), (1920, 1080));
        // Stretch scales each axis on its own.
        assert_eq!(buffer_size((1280, 1440), (2560, 1440), FitMode::Stretch), (1280, 1440));
    }

    #[test]
    fn zero_sizes_do_not_panic() {
        for mode in [FitMode::Cover, FitMode::Contain, FitMode::Stretch, FitMode::Center] {
            compute((0, 0), (100, 100), mode);
            compute((100, 100), (0, 0), mode);
            compute((0, 0), (0, 0), mode);
            buffer_size((0, 0), (100, 100), mode);
            buffer_size((100, 100), (0, 0), mode);
        }
    }
}
