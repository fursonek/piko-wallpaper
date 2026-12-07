//! Renders a range of clock looks over a test background into a PNG, for looking at the result.
//!
//! `cargo run -p piko-clock --example render_clock -- out.png`

use piko_clock::{Area, ClockText, Metrics, Renderer};
use piko_core::config::{Clock, ClockDate, ClockHours, ClockPosition, ClockStyle};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "clock.png".into());
    let renderer = Renderer::new().expect("renderer");
    let area = Area { x: 0, y: 0, width: 1920, height: 1080 };
    let (cell_w, cell_h) = (960u32, 420u32);
    let base =
        Clock { position: ClockPosition::Left, hours: ClockHours::H24, ..Default::default() };
    let faces = [
        Clock { style: ClockStyle::Modern, size: 1.45, ..base.clone() },
        Clock { style: ClockStyle::Thin, hours: ClockHours::H12, seconds: true, ..base.clone() },
        Clock { style: ClockStyle::Serif, italic: true, color: "#ffd9a0".into(), ..base.clone() },
        Clock { style: ClockStyle::Mono, date_format: ClockDate::Numeric, ..base.clone() },
        Clock {
            font: "Bahnschrift".into(),
            weight: 700,
            spacing: 0.08,
            date_uppercase: true,
            date_color: "#7fd4ff".into(),
            ..base.clone()
        },
        Clock {
            font: "Impact".into(),
            size: 1.3,
            backdrop: 0.45,
            shadow: 0.0,
            date_format: ClockDate::Short,
            ..base.clone()
        },
        Clock {
            font: "Georgia".into(),
            color: "#1a1a22".into(),
            shadow: 0.0,
            date_above: true,
            date_size: 1.6,
            ..base.clone()
        },
        Clock {
            font: "Segoe Script".into(),
            color: "#ff8fc7".into(),
            shadow: 1.0,
            date_format: ClockDate::Custom,
            date_pattern: "d MMMM yyyy".into(),
            ..base.clone()
        },
    ];
    let mut sheet = image::RgbaImage::new(cell_w * 2, cell_h * faces.len().div_ceil(2) as u32);

    for (index, config) in faces.into_iter().enumerate() {
        let (row, column) = (index / 2, (index % 2) as u32);
        {
            let metrics = Metrics::new(&config, area);
            let face =
                renderer.render(&ClockText::now(&config), &config, &metrics).expect("render");
            let (ox, oy) = (column * cell_w, row as u32 * cell_h);
            for y in 0..cell_h {
                for x in 0..cell_w {
                    // Dark on the left of each cell, bright on the right.
                    let t = x as f32 / cell_w as f32;
                    let bg = [20.0 + 225.0 * t, 40.0 + 190.0 * t, 90.0 + 150.0 * t];
                    let (fx, fy) = (x as i64 - 40, y as i64 - 40);
                    let mut px = bg;
                    if fx >= 0 && fy >= 0 && (fx as u32) < face.width && (fy as u32) < face.height {
                        let i = ((fy as u32 * face.width + fx as u32) * 4) as usize;
                        let a = f32::from(face.pixels[i + 3]) / 255.0;
                        // BGRA premultiplied over the background.
                        px = [
                            f32::from(face.pixels[i + 2]) + bg[0] * (1.0 - a),
                            f32::from(face.pixels[i + 1]) + bg[1] * (1.0 - a),
                            f32::from(face.pixels[i]) + bg[2] * (1.0 - a),
                        ];
                    }
                    sheet.put_pixel(
                        ox + x,
                        oy + y,
                        image::Rgba([px[0] as u8, px[1] as u8, px[2] as u8, 255]),
                    );
                }
            }
        }
    }
    sheet.save(&out).expect("save");
    println!("wrote {out}");
}
