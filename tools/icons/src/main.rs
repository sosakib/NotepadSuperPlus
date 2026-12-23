//! cargo run --release -p nsp-icons               refresh the pictures in the repository
//! cargo run --release -p nsp-icons -- all DIR    one picture for every file type

use nsp_icons::{Res, draw, each_type, icns, ico, kinds, render, sheet};
use std::fs;
use std::path::Path;

fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            let icon = root.join("assets/icon");
            fs::create_dir_all(&icon)?;
            fs::write(icon.join("notepad-super-plus.svg"), draw::app(1024, false))?;
            ico(
                &icon.join("notepad-super-plus.ico"),
                &[16, 20, 24, 32, 40, 48, 64, 128, 256],
                |s| draw::app(s, false),
            )?;
            // Apple's grid leaves a margin around the tile.
            icns(
                &icon.join("notepad-super-plus.icns"),
                &[16, 32, 64, 128, 256, 512, 1024],
                |s| draw::app(s, true),
            )?;
            for size in [32, 128, 256, 512, 1024] {
                let img = render(&draw::app(size, false), size)?;
                img.save(icon.join(format!("{size}.png")))?;
            }
            let app = root.join("crates/nsp-app/assets");
            render(&draw::app(256, false), 256)?.save(app.join("icon.png"))?;
            render(&draw::app(512, false), 512)?.save(app.join("logo.png"))?;
            sheet()?.save(icon.join("file-types.png"))?;
        }
        ["all", dir] => {
            let dir = Path::new(dir);
            fs::create_dir_all(dir)?;
            each_type(|k| {
                let png = render(&draw::file(k, 256), 256)?;
                Ok(png.save(dir.join(format!("{}.png", k.extension)))?)
            })?;
        }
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
