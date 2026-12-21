//! Image wallpapers, laid out once on the CPU at the exact size of the monitor. The result is
//! handed to the compositor as it is, so showing an image takes no GPU device or rendering of
//! ours after loading.

use std::io::{BufRead, Seek};
use std::path::Path;

use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Limits};
use piko_core::FitMode;

use crate::RenderError;

/// Decodes the image at `path` and lays it out on a black canvas of `size` pixels the way
/// `fit` says. Returns opaque BGRA pixels, top row first.
pub fn fit_image(path: &Path, fit: FitMode, size: (u32, u32)) -> Result<Vec<u8>, RenderError> {
    let reader = ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|source| RenderError::Io { path: path.to_owned(), source })?;
    let image = decode_upright(reader).map_err(|e| RenderError::Image(e.to_string()))?;
    Ok(lay_out(image, fit, size))
}

/// Decodes an image and turns it the right way up: cameras and phones store a photo as the
/// sensor saw it, with a note saying how to turn it.
fn decode_upright<R: BufRead + Seek>(reader: ImageReader<R>) -> ImageResult<DynamicImage> {
    let mut decoder = reader.into_decoder()?;
    // As `ImageReader::decode` does: an image is refused rather than decoded into more memory
    // than is reasonable.
    let mut limits = Limits::default();
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    // A photo with a damaged note is still worth showing.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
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
    fn photos_are_turned_the_right_way_up() {
        use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};

        // 32x16, dark on the left and bright on the right.
        let mut pixels = Vec::new();
        for _ in 0..16 {
            pixels.extend((0..32).map(|x| if x < 16 { 20 } else { 230 }));
        }
        // The smallest EXIF block there is: one entry, the orientation.
        let photo = |orientation: u8| {
            let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
            exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
            let mut file = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut file, 95);
            encoder.set_exif_metadata(exif).unwrap();
            encoder.write_image(&pixels, 32, 16, ExtendedColorType::L8).unwrap();
            let reader = ImageReader::new(std::io::Cursor::new(file)).with_guessed_format();
            decode_upright(reader.unwrap()).unwrap().into_luma8()
        };
        let upright = photo(1);
        assert_eq!(upright.dimensions(), (32, 16));
        // Turned a quarter clockwise, the dark left side ends up at the top.
        let turned = photo(6);
        assert_eq!(turned.dimensions(), (16, 32));
        assert!(turned.get_pixel(8, 4).0[0] < 60 && turned.get_pixel(8, 28).0[0] > 200);
    }

    #[test]
    fn lays_out_bgra_over_black() {
        // A 2x1 image: opaque red and half-transparent blue, centered on a 4x1 canvas.
        let image = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]);
        let pixels = lay_out(DynamicImage::ImageRgba8(image.unwrap()), FitMode::Center, (4, 1));
        assert_eq!(pixels, [0, 0, 0, 255, 0, 0, 255, 255, 128, 0, 0, 255, 0, 0, 0, 255]);
    }
}
