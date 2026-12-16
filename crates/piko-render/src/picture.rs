//! Image wallpapers, laid out once on the CPU at the exact size of the monitor. The result is
//! handed to the compositor as it is, so showing an image takes no GPU device or rendering of
//! ours after loading.

use std::path::Path;

use image::DynamicImage;
use image::imageops::FilterType;
use piko_core::FitMode;

use crate::RenderError;

/// Decodes the image at `path` and lays it out on a black canvas of `size` pixels the way
/// `fit` says. Returns opaque BGRA pixels, top row first.
pub fn fit_image(path: &Path, fit: FitMode, size: (u32, u32)) -> Result<Vec<u8>, RenderError> {
    let image = image::ImageReader::open(path)
        .map_err(|source| RenderError::Io { path: path.to_owned(), source })?
        .with_guessed_format()
        .map_err(|source| RenderError::Io { path: path.to_owned(), source })?
        .decode()
        .map_err(|e| RenderError::Image(e.to_string()))?;
    Ok(lay_out(image, fit, size))
}

fn lay_out(image: DynamicImage, fit: FitMode, (width, height): (u32, u32)) -> Vec<u8> {
    let mut canvas = [0, 0, 0, 255].repeat(width as usize * height as usize);
    let Some(placement) = place(fit, (image.width(), image.height()), (width, height)) else {
        return canvas;
    };
    let Placement { source, target } = placement;

    // Only the visible part of the image is scaled.
    let cropped = if source == (Rect { x: 0, y: 0, width: image.width(), height: image.height() }) {
        image
    } else {
        image.crop_imm(source.x, source.y, source.width, source.height)
    };
    let scaled = if (cropped.width(), cropped.height()) == (target.width, target.height) {
        cropped
    } else {
        cropped.resize_exact(target.width, target.height, FilterType::CatmullRom)
    };
    let pixels = scaled.into_rgba8();

    let stride = width as usize * 4;
    for (row, line) in pixels.rows().enumerate() {
        let start = (target.y as usize + row) * stride + target.x as usize * 4;
        let out = &mut canvas[start..start + target.width as usize * 4];
        for (out, pixel) in out.as_chunks_mut::<4>().0.iter_mut().zip(line) {
            // Transparent parts show the black behind them.
            let [r, g, b, a] = pixel.0;
            let over_black = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            out.copy_from_slice(&[over_black(b), over_black(g), over_black(r), 255]);
        }
    }
    canvas
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Which part of the image is shown, and where on the canvas.
#[derive(Debug, PartialEq, Eq)]
struct Placement {
    source: Rect,
    target: Rect,
}

/// `None` when no part of the image is visible.
fn place(fit: FitMode, image: (u32, u32), canvas: (u32, u32)) -> Option<Placement> {
    let (iw, ih) = (f64::from(image.0.max(1)), f64::from(image.1.max(1)));
    let (cw, ch) = (f64::from(canvas.0), f64::from(canvas.1));
    let (sx, sy) = (cw / iw, ch / ih);
    // Canvas pixels per image pixel along each axis.
    let (kx, ky) = match fit {
        FitMode::Cover => (sx.max(sy), sx.max(sy)),
        FitMode::Contain => (sx.min(sy), sx.min(sy)),
        FitMode::Stretch => (sx, sy),
        // Whole pixels, so the image is not resampled.
        FitMode::Center => (1.0, 1.0),
    };
    let axis = |image: f64, canvas: f64, k: f64| {
        let shown = image * k;
        let origin = if fit == FitMode::Center {
            ((canvas - shown) / 2.0).floor()
        } else {
            (canvas - shown) / 2.0
        };
        let start = origin.round().clamp(0.0, canvas);
        let end = (origin + shown).round().clamp(0.0, canvas);
        let from = ((start - origin) / k).round().clamp(0.0, image);
        let to = ((end - origin) / k).round().clamp(0.0, image);
        (end > start && to > from).then_some((
            from as u32,
            (to - from) as u32,
            start as u32,
            (end - start) as u32,
        ))
    };
    let (src_x, src_w, dst_x, dst_w) = axis(iw, cw, kx)?;
    let (src_y, src_h, dst_y, dst_h) = axis(ih, ch, ky)?;
    Some(Placement {
        source: Rect { x: src_x, y: src_y, width: src_w, height: src_h },
        target: Rect { x: dst_x, y: dst_y, width: dst_w, height: dst_h },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn cover_crops_the_image() {
        // 4:3 image on a 16:9 canvas: full width, the middle 3/4 of the height.
        let placed = place(FitMode::Cover, (400, 300), (1600, 900)).unwrap();
        assert_eq!(placed.source, rect(0, 38, 400, 225));
        assert_eq!(placed.target, rect(0, 0, 1600, 900));
    }

    #[test]
    fn contain_leaves_borders() {
        let placed = place(FitMode::Contain, (400, 300), (1600, 900)).unwrap();
        assert_eq!(placed.source, rect(0, 0, 400, 300));
        assert_eq!(placed.target, rect(200, 0, 1200, 900));
    }

    #[test]
    fn stretch_fills_the_canvas() {
        let placed = place(FitMode::Stretch, (400, 300), (1600, 900)).unwrap();
        assert_eq!(placed.source, rect(0, 0, 400, 300));
        assert_eq!(placed.target, rect(0, 0, 1600, 900));
    }

    #[test]
    fn center_keeps_the_pixels() {
        let small = place(FitMode::Center, (400, 300), (1600, 900)).unwrap();
        assert_eq!(small.source, rect(0, 0, 400, 300));
        assert_eq!(small.target, rect(600, 300, 400, 300));
        // Larger than the canvas: the middle is shown, one to one.
        let large = place(FitMode::Center, (3840, 2160), (1920, 1080)).unwrap();
        assert_eq!(large.source, rect(960, 540, 1920, 1080));
        assert_eq!(large.target, rect(0, 0, 1920, 1080));
    }

    #[test]
    fn lays_out_bgra_over_black() {
        // A 2x1 image: opaque red and half-transparent blue, centered on a 4x1 canvas.
        let image = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]);
        let pixels = lay_out(DynamicImage::ImageRgba8(image.unwrap()), FitMode::Center, (4, 1));
        assert_eq!(pixels, [0, 0, 0, 255, 0, 0, 255, 255, 128, 0, 0, 255, 0, 0, 0, 255]);
    }
}
