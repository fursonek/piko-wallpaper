//! Prints the spectrum of whatever the computer is playing, as a row of bars.
//!
//! ```text
//! cargo run -p piko-audio --example listen
//! ```

use std::time::Duration;

fn main() {
    let capture = piko_audio::AudioCapture::start();
    let seconds: u64 = std::env::args().nth(1).and_then(|arg| arg.parse().ok()).unwrap_or(10);
    for _ in 0..seconds * 10 {
        std::thread::sleep(Duration::from_millis(100));
        let spectrum = capture.spectrum();
        let bars: String = spectrum
            .bands
            .iter()
            .map(|band| {
                [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][(band * 8.0).round() as usize]
            })
            .collect();
        println!(
            "{bars}| level {:.2} bass {:.2} mid {:.2} treble {:.2}",
            spectrum.level, spectrum.bass, spectrum.mid, spectrum.treble
        );
    }
}
