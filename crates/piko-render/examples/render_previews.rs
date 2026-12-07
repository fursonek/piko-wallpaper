//! Renders every shader wallpaper in a directory into one contact sheet, to check that they
//! compile and to see how they look.
//!
//! `cargo run -p piko-render --example render_previews -- <wallpapers dir> <out.png> [seconds]`

use image::{RgbaImage, imageops};
use piko_render::{Gpu, render_shader_preview};

const TILE: (u32, u32) = (480, 270);
const COLUMNS: u32 = 4;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: render_previews <wallpapers dir> <out.png> [seconds]";
    let dir = args.next().expect(usage);
    let out = args.next().expect(usage);
    let time: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(6.0);

    let mut shaders: Vec<_> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|entry| entry.path().join("main.wgsl"))
        .filter(|path| path.is_file())
        .collect();
    shaders.sort();

    let gpu = Gpu::new(false)?;
    let rows = (shaders.len() as u32).div_ceil(COLUMNS);
    let mut sheet = RgbaImage::new(TILE.0 * COLUMNS, TILE.1 * rows.max(1));
    let mut failed = 0;
    for (index, path) in shaders.iter().enumerate() {
        let name = path.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy();
        let source = std::fs::read_to_string(path)?;
        // Properties are rendered with their defaults; a bare shader file has none.
        let params = match piko_core::Manifest::load(&path.with_file_name("wallpaper.toml")) {
            Ok(manifest) => piko_render::shader_params(&manifest, None),
            Err(_) => Vec::new(),
        };
        match render_shader_preview(&gpu, &source, &params, TILE.0, TILE.1, time) {
            Ok(tile) => {
                let (column, row) = (index as u32 % COLUMNS, index as u32 / COLUMNS);
                imageops::replace(
                    &mut sheet,
                    &tile,
                    (column * TILE.0).into(),
                    (row * TILE.1).into(),
                );
                println!("{index:>2} ok      {name}");
            }
            Err(err) => {
                failed += 1;
                println!("{index:>2} FAILED  {name}\n{err}");
            }
        }
    }
    sheet.save(&out)?;
    println!("{} shaders, {failed} failed -> {out}", shaders.len());
    if failed > 0 {
        std::process::exit(1);
    }
    Ok(())
}
