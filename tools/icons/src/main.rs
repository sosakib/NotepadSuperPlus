//! Draws every icon the project ships.
//!
//!     cargo run --release -p nsp-icons               refresh the pictures in the repository
//!     cargo run --release -p nsp-icons -- all DIR    every file type, for the installers
//!
//! One place decides what the icons look like. Small sizes are drawn separately with less
//! on them, because a scaled down picture of a detailed icon is a smudge.

mod draw;
mod motifs;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::error::Error;
use std::fs;
use std::path::Path;

type Res<T> = Result<T, Box<dyn Error>>;

const TABLE: &str = include_str!("../../../crates/nsp-app/assets/filetypes.txt");

pub struct Kind {
    pub family: &'static str,
    pub colors: [&'static str; 2],
    pub extension: &'static str,
}

fn kinds() -> Vec<Kind> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .flat_map(|l| {
            let p: Vec<_> = l.split('|').map(str::trim).collect();
            let (family, colors) = (p[0], [p[1], p[2]]);
            p[3].split_whitespace().map(move |extension| Kind {
                family,
                colors,
                extension,
            })
        })
        .collect()
}

fn render(svg: &str, size: u32) -> Res<RgbaImage> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let mut map = tiny_skia::Pixmap::new(size, size).ok_or("no size")?;
    let k = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut map.as_mut(),
    );
    let mut out = RgbaImage::new(size, size);
    for (o, p) in out.pixels_mut().zip(map.pixels()) {
        let c = p.demultiply();
        o.0 = [c.red(), c.green(), c.blue(), c.alpha()];
    }
    Ok(out)
}

fn ico(path: &Path, draw: impl Fn(u32) -> String) -> Res<()> {
    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
        let img = render(&draw(size), size)?;
        frames.push(IcoFrame::as_png(
            &img,
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    IcoEncoder::new(fs::File::create(path)?).encode_images(&frames)?;
    Ok(())
}

fn icns(path: &Path, draw: impl Fn(u32) -> String) -> Res<()> {
    let mut family = icns::IconFamily::new();
    for size in [16, 32, 64, 128, 256, 512, 1024] {
        let img = render(&draw(size), size)?;
        let img = icns::Image::from_data(icns::PixelFormat::RGBA, size, size, img.into_raw())?;
        family.add_icon(&img)?;
    }
    family.write(fs::File::create(path)?)?;
    Ok(())
}

fn every_type(dir: &Path) -> Res<()> {
    for sub in ["ico", "icns", "png"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    let all = kinds();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|s| -> Res<()> {
        let work: Vec<_> = all
            .chunks(all.len().div_ceil(threads))
            .map(|part| {
                s.spawn(move || -> Result<(), String> {
                    for k in part {
                        let name = k.extension;
                        let at = |sub: &str, ext: &str| dir.join(sub).join(format!("{name}.{ext}"));
                        let go = || -> Res<()> {
                            ico(&at("ico", "ico"), |s| draw::file(k, s))?;
                            icns(&at("icns", "icns"), |s| draw::file(k, s))?;
                            render(&draw::file(k, 256), 256)?.save(at("png", "png"))?;
                            Ok(())
                        };
                        go().map_err(|e| format!("{name}: {e}"))?;
                    }
                    Ok(())
                })
            })
            .collect();
        for w in work {
            w.join().map_err(|_| "a thread failed")??;
        }
        Ok(())
    })
}

/// All file types on one picture, for the README.
fn sheet() -> Res<RgbaImage> {
    const CELL: u32 = 120;
    let all = kinds();
    let columns = 11;
    let rows = (all.len() as u32).div_ceil(columns);
    let mut out = RgbaImage::new(columns * CELL, rows * CELL);
    for (i, k) in all.iter().enumerate() {
        let img = render(&draw::file(k, 256), 104)?;
        let (x, y) = (i as u32 % columns * CELL, i as u32 / columns * CELL);
        image::imageops::overlay(&mut out, &img, i64::from(x + 8), i64::from(y + 8));
    }
    Ok(out)
}

fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            let icon = root.join("assets/icon");
            fs::create_dir_all(&icon)?;
            fs::write(icon.join("notepad-super-plus.svg"), draw::app(1024, false))?;
            ico(&icon.join("notepad-super-plus.ico"), |s| {
                draw::app(s, false)
            })?;
            // Apple's grid leaves a margin around the tile.
            icns(&icon.join("notepad-super-plus.icns"), |s| {
                draw::app(s, true)
            })?;
            for size in [32, 128, 256, 512, 1024] {
                let img = render(&draw::app(size, false), size)?;
                img.save(icon.join(format!("{size}.png")))?;
            }
            let app = root.join("crates/nsp-app/assets");
            render(&draw::app(256, false), 256)?.save(app.join("icon.png"))?;
            render(&draw::app(512, false), 512)?.save(app.join("logo.png"))?;
            sheet()?.save(icon.join("file-types.png"))?;
        }
        ["all", dir] => every_type(Path::new(dir))?,
        ["one", ext, size, path] => {
            let size: u32 = size.parse()?;
            let k = kinds().into_iter().find(|k| k.extension == ext);
            let svg = k.map_or_else(|| draw::app(size, false), |k| draw::file(&k, size));
            render(&svg, size)?.save(path)?;
        }
        _ => return Err("usage: nsp-icons [all DIR]".into()),
    }
    Ok(())
}
