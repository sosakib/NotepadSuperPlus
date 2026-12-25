//! Draws every icon the project ships.
//!
//! One place decides what the icons look like. Small sizes are drawn separately with less
//! on them, because a scaled down picture of a detailed icon is a smudge.

mod curve;
pub mod draw;
mod motifs;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::error::Error;
use std::fs;
use std::path::Path;

pub type Res<T> = Result<T, Box<dyn Error>>;

const TABLE: &str = include_str!("../../../crates/nsp-app/assets/filetypes.txt");

/// Every icon exists twice. Which one is shown is up to the people who look at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Light,
    Dark,
}

impl Look {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    /// What is added to the name of a file.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Light => "",
            Self::Dark => "-dark",
        }
    }
}

pub struct Kind {
    pub family: &'static str,
    pub colors: [&'static str; 2],
    pub extension: &'static str,
}

/// Every file type of the table.
pub fn kinds() -> Vec<Kind> {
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

pub fn render(svg: &str, size: u32) -> Res<RgbaImage> {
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

/// A Windows icon with every size drawn for itself.
pub fn ico(path: &Path, sizes: &[u32], draw: impl Fn(u32) -> String) -> Res<()> {
    let mut frames = Vec::new();
    for &size in sizes {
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

/// The same for macOS.
pub fn icns(path: &Path, sizes: &[u32], draw: impl Fn(u32) -> String) -> Res<()> {
    let mut family = icns::IconFamily::new();
    for &size in sizes {
        let img = render(&draw(size), size)?;
        let img = icns::Image::from_data(icns::PixelFormat::RGBA, size, size, img.into_raw())?;
        family.add_icon(&img)?;
    }
    family.write(fs::File::create(path)?)?;
    Ok(())
}

/// Runs `f` for every file type, on all processors.
pub fn each_type(f: impl Fn(&Kind) -> Res<()> + Sync) -> Res<()> {
    let all = kinds();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let f = &f;
    std::thread::scope(|s| -> Res<()> {
        let work: Vec<_> = all
            .chunks(all.len().div_ceil(threads))
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .try_for_each(|k| f(k).map_err(|e| format!("{}: {e}", k.extension)))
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
pub fn sheet(look: Look) -> Res<RgbaImage> {
    const CELL: u32 = 120;
    let all = kinds();
    let columns = 11;
    let rows = (all.len() as u32).div_ceil(columns);
    let mut out = RgbaImage::new(columns * CELL, rows * CELL);
    for (i, k) in all.iter().enumerate() {
        let img = render(&draw::file(k, 256, look), 104)?;
        let (x, y) = (i as u32 % columns * CELL, i as u32 / columns * CELL);
        image::imageops::overlay(&mut out, &img, i64::from(x + 8), i64::from(y + 8));
    }
    Ok(out)
}
