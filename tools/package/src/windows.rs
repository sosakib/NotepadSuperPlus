//! A setup program and a portable archive.

use crate::{EXE, Job, NAME, VERSION, copy, run, types, write};
use image::RgbImage;
use nsp_icons::{Look, Res, draw, each_type, ico, kinds, render};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// The picture on the first and last page: the evening sky of the icon, and the icon.
fn sidebar(path: &Path) -> Res<()> {
    let (w, h) = (328, 628);
    let mut out = RgbImage::from_fn(w, h, |x, y| {
        let t = (x as f32 / w as f32 * 0.35 + y as f32 / h as f32 * 0.65) * 3.0;
        const STOPS: [[f32; 3]; 4] = [
            [255.0, 179.0, 71.0],
            [255.0, 107.0, 74.0],
            [236.0, 58.0, 125.0],
            [108.0, 34.0, 168.0],
        ];
        let i = (t as usize).min(2);
        let mix = |c: usize| {
            let (a, b) = (STOPS[i][c], STOPS[i + 1][c]);
            (a + (b - a) * (t - i as f32)) as u8
        };
        image::Rgb([mix(0), mix(1), mix(2)])
    });
    let icon = render(&draw::app(208, false, Look::Light), 208)?;
    for (x, y, p) in icon.enumerate_pixels() {
        let under = out.get_pixel_mut(x + 60, y + 150);
        let a = f32::from(p.0[3]) / 255.0;
        for c in 0..3 {
            under.0[c] = (f32::from(p.0[c]) * a + f32::from(under.0[c]) * (1.0 - a)) as u8;
        }
    }
    Ok(out.save(path)?)
}

/// The list that both installing and removing go through, so nothing is left behind.
fn types_script() -> String {
    let mut s = String::from("!macro EACH_TYPE ACTION\n");
    for k in kinds() {
        let what = types::description(k.extension);
        let _ = writeln!(
            s,
            "  !insertmacro ${{ACTION}} \"{}\" \"{what}\"",
            k.extension
        );
    }
    s + "!macroend\n"
}

pub fn package(job: &Job) -> Res<()> {
    let app = job.stage.join("app");
    copy(&job.binary, app.join(format!("{EXE}.exe")))?;
    copy(job.root.join("LICENSE"), app.join("LICENSE.txt"))?;

    // The portable version has no use for the icons: they need registry entries.
    let zip = job
        .dist
        .join(format!("{EXE}-{VERSION}-windows-x64-portable.zip"));
    if cfg!(windows) {
        if zip.exists() {
            fs::remove_file(&zip)?;
        }
        // The tar of Windows writes archives by the name of the file.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let tar = Path::new(&system).join("System32/tar.exe");
        run(tar, &[&"-a", &"-c", &"-f", &zip, &"-C", &app, &"."])?;
    }

    let icons = app.join("icons");
    fs::create_dir_all(&icons)?;
    each_type(|k| {
        let to = icons.join(format!("{}.ico", k.extension));
        ico(&to, &SIZES, |s| draw::file(k, s, Look::Light))
    })?;
    write(job.stage.join("types.nsh"), types_script())?;
    sidebar(&job.stage.join("sidebar.bmp"))?;
    copy(
        job.root.join("assets/icon/notepad-super-plus.ico"),
        job.stage.join("app.ico"),
    )?;
    let script = job.stage.join("installer.nsi");
    copy(job.root.join("packaging/windows/installer.nsi"), &script)?;
    let setup = job
        .dist
        .join(format!("{EXE}-{VERSION}-windows-x64-setup.exe"));
    let define = |k: &str, v: &str| format!("-D{k}={v}");
    run(
        std::env::var("MAKENSIS").unwrap_or_else(|_| "makensis".into()),
        &[
            &"-V2",
            &"-WX",
            &define("NAME", NAME),
            &define("EXE", EXE),
            &define("VERSION", VERSION),
            &define("OUT", &setup.to_string_lossy()),
            &script,
        ],
    )
}
