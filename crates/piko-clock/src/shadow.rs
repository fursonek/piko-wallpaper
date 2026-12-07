//! A soft drop shadow under the rendered text, so the clock stays readable on any wallpaper.

/// Adds a blurred black shadow beneath premultiplied BGRA `pixels`.
///
/// `radius` is the blur radius in pixels, `offset` moves the shadow down, `strength` is its
/// peak opacity (`0.0..=1.0`).
pub fn add_shadow(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    offset: usize,
    strength: f32,
) {
    if width == 0 || height == 0 || pixels.len() < width * height * 4 {
        return;
    }
    let mut alpha: Vec<f32> =
        pixels.as_chunks::<4>().0.iter().map(|p| f32::from(p[3]) / 255.0).collect();
    // Three box blurs are a close match for a gaussian.
    let mut scratch = vec![0.0f32; alpha.len()];
    for _ in 0..3 {
        box_blur(&alpha, &mut scratch, width, height, radius, true);
        box_blur(&scratch, &mut alpha, width, height, radius, false);
    }

    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (index % width, index / width);
        let shadow = if y >= offset { alpha[(y - offset) * width + x] * strength } else { 0.0 };
        let text = f32::from(pixel[3]) / 255.0;
        // The shadow is black, so it only adds coverage beneath the text.
        let combined = text + shadow * (1.0 - text);
        pixel[3] = (combined * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

fn box_blur(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    height: usize,
    radius: usize,
    horizontal: bool,
) {
    if radius == 0 {
        target.copy_from_slice(source);
        return;
    }
    let (lines, length, step, line_step) =
        if horizontal { (height, width, 1, width) } else { (width, height, width, 1) };
    let window = (2 * radius + 1) as f32;
    for line in 0..lines {
        let start = line * line_step;
        let at = |i: usize| source[start + i * step];
        let mut sum: f32 = (0..=radius.min(length - 1)).map(at).sum();
        for i in 0..length {
            target[start + i * step] = sum / window;
            if i + radius + 1 < length {
                sum += at(i + radius + 1);
            }
            if i >= radius {
                sum -= at(i - radius);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_spreads_below_and_keeps_the_text() {
        let (width, height) = (21, 21);
        let mut pixels = vec![0u8; width * height * 4];
        let center = (10 * width + 10) * 4;
        pixels[center..center + 4].copy_from_slice(&[255, 255, 255, 255]);

        add_shadow(&mut pixels, width, height, 2, 3, 1.0);

        assert_eq!(&pixels[center..center + 4], &[255, 255, 255, 255]);
        let alpha = |x: usize, y: usize| pixels[(y * width + x) * 4 + 3];
        assert!(alpha(10, 13) > 0, "shadow is centred below the text");
        assert!(alpha(10, 13) > alpha(10, 7), "and is offset downwards");
        assert_eq!(alpha(0, 0), 0);
        // Colour channels of the shadow stay black.
        assert_eq!(pixels[(13 * width + 10) * 4], 0);
    }
}
