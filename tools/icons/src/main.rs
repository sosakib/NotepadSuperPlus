//! cargo run --release -p nsp-icons               refresh the pictures in the repository
//! cargo run --release -p nsp-icons -- all DIR    every file type, light and dark
//! cargo run --release -p nsp-icons -- one md 256 a.png [dark]    a single one

use nsp_icons::{Look, Res, draw, each_type, icns, ico, kinds, render, sheet};
use std::fs;
use std::path::Path;

/// One file type, or the app itself for any other word.
fn one(ext: &str, size: &str, path: &str, look: Look) -> Res<()> {
    let size: u32 = size.parse()?;
    let k = kinds().into_iter().find(|k| k.extension == ext);
    let svg = k.map_or_else(
        || draw::app(size, false, look),
        |k| draw::file(&k, size, look),
    );
    Ok(render(&svg, size)?.save(path)?)
}

fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            let icon = root.join("assets/icon");
            let app = root.join("crates/nsp-app/assets");
            let branding = root.join("assets/branding");
            fs::create_dir_all(&icon)?;
            for look in Look::ALL {
                let end = look.suffix();
                let name = |kind: &str| icon.join(format!("notepad-super-plus{end}.{kind}"));
                fs::write(name("svg"), draw::app(1024, false, look))?;
                ico(&name("ico"), &[16, 20, 24, 32, 40, 48, 64, 128, 256], |s| {
                    draw::app(s, false, look)
                })?;
                // Apple's grid leaves a margin around the tile.
                icns(&name("icns"), &[16, 32, 64, 128, 256, 512, 1024], |s| {
                    draw::app(s, true, look)
                })?;
                for size in [32, 128, 256, 512, 1024] {
                    let img = render(&draw::app(size, false, look), size)?;
                    img.save(icon.join(format!("{size}{end}.png")))?;
                    if [128, 256].contains(&size) {
                        let name = format!("notepad-super-plus-{size}{end}.png");
                        img.save(branding.join(name))?;
                    }
                }
                render(&draw::app(256, false, look), 256)?
                    .save(app.join(format!("icon{end}.png")))?;
                render(&draw::app(512, false, look), 512)?
                    .save(app.join(format!("logo{end}.png")))?;
                // The title bar shows it at 24 points, where the large drawing would be a smudge.
                render(&draw::app(48, false, look), 48)?
                    .save(app.join(format!("mark{end}.png")))?;
                sheet(look)?.save(icon.join(format!("file-types{end}.png")))?;
            }
        }
        ["all", dir] => {
            for look in Look::ALL {
                let dir = Path::new(dir).join(format!("{look:?}").to_lowercase());
                fs::create_dir_all(&dir)?;
                each_type(|k| {
                    let png = render(&draw::file(k, 256, look), 256)?;
                    Ok(png.save(dir.join(format!("{}.png", k.extension)))?)
                })?;
            }
        }
        ["one", ext, size, path] => one(ext, size, path, Look::Light)?,
        ["one", ext, size, path, "dark"] => one(ext, size, path, Look::Dark)?,
        _ => return Err("usage: nsp-icons [all DIR | one TYPE SIZE FILE [dark]]".into()),
    }
    Ok(())
}
