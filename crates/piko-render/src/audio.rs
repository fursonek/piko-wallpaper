//! What the computer is playing, as a shader sees it.

/// How many frequency bands a shader can see.
pub const BANDS: usize = 64;

/// Loudness of the system's audio output for one frame, each value `0.0..=1.0`. All zero
/// while nothing plays, and for wallpapers that did not ask for the `audio` permission.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioFrame {
    /// Overall loudness, bass, mids and treble.
    pub levels: [f32; 4],
    /// From low to high pitch.
    pub bands: [f32; BANDS],
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self { levels: [0.0; 4], bands: [0.0; BANDS] }
    }
}

impl AudioFrame {
    /// A made-up moment of music for thumbnails, so wallpapers that react to sound show
    /// what they do.
    pub fn sample(time: f32) -> Self {
        let mut frame = Self::default();
        for (index, band) in frame.bands.iter_mut().enumerate() {
            let x = index as f32 / BANDS as f32;
            // Loud at the bottom, thinning out towards the top, with a few peaks on the way.
            let shape = 0.85 - 0.55 * x;
            let peaks = 0.5 + 0.5 * (x * 23.0 + time * 1.7).sin() * (x * 7.0 - time).cos();
            *band = (shape * (0.45 + 0.55 * peaks)).clamp(0.0, 1.0);
        }
        let mean = |range: std::ops::Range<usize>| {
            frame.bands[range.clone()].iter().sum::<f32>() / range.len() as f32
        };
        frame.levels = [mean(0..BANDS), mean(0..21), mean(21..45), mean(45..BANDS)];
        frame
    }

    /// The bands as the uniform buffer holds them: four to a `vec4f`.
    pub(crate) fn packed(&self) -> [[f32; 4]; BANDS / 4] {
        std::array::from_fn(|index| std::array::from_fn(|part| self.bands[index * 4 + part]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_in_range_and_packs_in_order() {
        let frame = AudioFrame::sample(6.0);
        assert!(frame.bands.iter().chain(&frame.levels).all(|v| (0.0..=1.0).contains(v)));
        assert!(frame.levels[1] > frame.levels[3], "bass is louder than treble");
        let packed = frame.packed();
        assert_eq!(packed[0][1], frame.bands[1]);
        assert_eq!(packed[15][3], frame.bands[63]);
    }
}
