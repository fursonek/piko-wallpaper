//! From samples to a [`Spectrum`]: a windowed FFT, folded into bands and smoothed.

use std::collections::VecDeque;

use crate::Spectrum;

/// How many frequency bands a wallpaper sees.
pub const BANDS: usize = 64;
/// Samples per analysis; a power of two. At 48 kHz this is 43 ms and 23 Hz per bin.
const WINDOW: usize = 2048;
const LOWEST_HZ: f32 = 40.0;
const HIGHEST_HZ: f32 = 16_000.0;
/// A band this quiet (dB below full scale) reads as zero...
const FLOOR_DB: f32 = -66.0;
/// ...and one this loud as one.
const RANGE_DB: f32 = 60.0;
/// Bands rise almost at once and fall this much per second, so beats stay readable.
const FALL_PER_SECOND: f32 = 1.8;
const RISE_PER_SECOND: f32 = 40.0;

pub struct Analyzer {
    rate: f32,
    /// The last [`WINDOW`] samples, mono.
    recent: VecDeque<f32>,
    /// Samples arrived since the last [`Analyzer::update`].
    fresh: bool,
    hann: Vec<f32>,
    current: Spectrum,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let hann = (0..WINDOW)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos())
            .collect();
        Self {
            rate: sample_rate.max(8000) as f32,
            recent: VecDeque::from(vec![0.0; WINDOW]),
            fresh: false,
            hann,
            current: Spectrum::default(),
        }
    }

    /// Takes in mono samples in `-1.0..=1.0`.
    pub fn push(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let skip = samples.len().saturating_sub(WINDOW);
        for &sample in &samples[skip..] {
            self.recent.pop_front();
            self.recent.push_back(if sample.is_finite() { sample } else { 0.0 });
        }
        self.fresh = true;
    }

    /// Analyses what was pushed and moves the spectrum towards it. `dt` is the time since
    /// the last call, in seconds. With nothing pushed since then, the spectrum falls to zero.
    pub fn update(&mut self, dt: f32) -> Spectrum {
        let target = if std::mem::take(&mut self.fresh) { self.measure() } else { [0.0; BANDS] };
        let dt = dt.clamp(0.0, 0.25);
        let rise = (dt * RISE_PER_SECOND).min(1.0);
        for (value, &target) in self.current.bands.iter_mut().zip(&target) {
            *value = if target > *value {
                *value + (target - *value) * rise
            } else {
                (*value - dt * FALL_PER_SECOND).max(target)
            };
        }

        let bands = &self.current.bands;
        let mean = |from_hz: f32, to_hz: f32| {
            let picked: Vec<f32> = (0..BANDS)
                .filter(|&band| (from_hz..to_hz).contains(&band_hz(band as f32 + 0.5)))
                .map(|band| bands[band])
                .collect();
            picked.iter().sum::<f32>() / picked.len().max(1) as f32
        };
        self.current.bass = mean(0.0, 250.0);
        self.current.mid = mean(250.0, 2000.0);
        self.current.treble = mean(2000.0, f32::MAX);
        self.current.level = bands.iter().sum::<f32>() / BANDS as f32;
        self.current
    }

    /// Loudness of each band in the most recent window, `0.0..=1.0`.
    fn measure(&self) -> [f32; BANDS] {
        let mut re: Vec<f32> = self.recent.iter().zip(&self.hann).map(|(s, w)| s * w).collect();
        let mut im = vec![0.0; WINDOW];
        fft(&mut re, &mut im);
        // A full-scale sine comes out as 1.0: the Hann window halves it, and half of what is
        // left sits in the negative frequencies.
        let scale = 4.0 / WINDOW as f32;
        let magnitude: Vec<f32> = (0..WINDOW / 2)
            .map(|bin| (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * scale)
            .collect();
        let at = |bin: f32| {
            let low = (bin.floor() as usize).min(magnitude.len() - 2);
            let part = (bin - low as f32).clamp(0.0, 1.0);
            magnitude[low] * (1.0 - part) + magnitude[low + 1] * part
        };

        let mut bands = [0.0; BANDS];
        for (band, value) in bands.iter_mut().enumerate() {
            let low = band_hz(band as f32) * WINDOW as f32 / self.rate;
            let high = band_hz(band as f32 + 1.0) * WINDOW as f32 / self.rate;
            // Low bands are narrower than a bin: read between the bins. Wide bands take their
            // loudest bin, so a single tone is not averaged away.
            let mut peak = at((low + high) / 2.0);
            let last = (high.ceil() as usize).min(magnitude.len());
            let first = (low.ceil() as usize).min(last);
            for &loudness in &magnitude[first..last] {
                peak = peak.max(loudness);
            }
            let db = 20.0 * (peak + 1e-9).log10();
            *value = ((db - FLOOR_DB) / RANGE_DB).clamp(0.0, 1.0);
        }
        bands
    }
}

/// The frequency where band `band` begins; fractions are fine.
fn band_hz(band: f32) -> f32 {
    LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(band / BANDS as f32)
}

/// In-place radix-2 FFT. The length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        let (step_re, step_im) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut w_re, mut w_im) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let t_re = re[b] * w_re - im[b] * w_im;
                let t_im = re[b] * w_im + im[b] * w_re;
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
                (w_re, w_im) = (w_re * step_re - w_im * step_im, w_re * step_im + w_im * step_re);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        (0..WINDOW)
            .map(|i| amplitude * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn band_of(hz: f32) -> usize {
        (0..BANDS).find(|&band| band_hz(band as f32 + 1.0) > hz).unwrap()
    }

    #[test]
    fn fft_finds_a_tone() {
        let mut re: Vec<f32> =
            (0..64).map(|i| (std::f32::consts::TAU * 5.0 * i as f32 / 64.0).cos()).collect();
        let mut im = vec![0.0; 64];
        fft(&mut re, &mut im);
        let magnitude: Vec<f32> = (0..32).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect();
        assert!((magnitude[5] - 32.0).abs() < 0.01, "{}", magnitude[5]);
        assert!(magnitude.iter().enumerate().all(|(bin, m)| bin == 5 || *m < 0.01));
    }

    #[test]
    fn a_tone_lights_up_its_band() {
        for hz in [80.0, 440.0, 1000.0, 6000.0] {
            let mut analyzer = Analyzer::new(48_000);
            analyzer.push(&sine(hz, 0.5, 48_000));
            let spectrum = analyzer.update(1.0);
            let loudest = (0..BANDS)
                .max_by(|a, b| spectrum.bands[*a].total_cmp(&spectrum.bands[*b]))
                .unwrap();
            assert!(loudest.abs_diff(band_of(hz)) <= 1, "{hz} Hz landed in band {loudest}");
            assert!(spectrum.bands[loudest] > 0.9, "{hz} Hz: {}", spectrum.bands[loudest]);
            // Far from the tone there is nothing.
            let far = if hz < 1000.0 { BANDS - 1 } else { 0 };
            assert!(spectrum.bands[far] < 0.05, "{hz} Hz leaked: {}", spectrum.bands[far]);
        }
    }

    #[test]
    fn sums_follow_where_the_sound_is() {
        let mut analyzer = Analyzer::new(44_100);
        analyzer.push(&sine(70.0, 0.8, 44_100));
        let spectrum = analyzer.update(1.0);
        assert!(spectrum.bass > spectrum.mid && spectrum.bass > spectrum.treble, "{spectrum:?}");
        assert!(spectrum.treble < 0.01);
        assert!(spectrum.level > 0.0);
    }

    #[test]
    fn silence_is_zero_and_sound_fades_out() {
        let mut analyzer = Analyzer::new(48_000);
        analyzer.push(&vec![0.0; WINDOW]);
        assert_eq!(analyzer.update(0.016), Spectrum::default());

        analyzer.push(&sine(440.0, 0.5, 48_000));
        let loud = analyzer.update(1.0);
        // Nothing arrives any more: it falls, and reaches zero.
        let falling = analyzer.update(0.1);
        assert!(falling.level < loud.level && falling.level > 0.0);
        for _ in 0..20 {
            analyzer.update(0.1);
        }
        assert_eq!(analyzer.update(0.1), Spectrum::default());
    }

    #[test]
    fn odd_input_is_harmless() {
        let mut analyzer = Analyzer::new(0);
        analyzer.push(&[]);
        analyzer.push(&[f32::NAN, f32::INFINITY, 2.0]);
        analyzer.push(&vec![0.25; WINDOW * 3]);
        let spectrum = analyzer.update(f32::NAN);
        assert!(spectrum.bands.iter().all(|band| band.is_finite()));
    }
}
