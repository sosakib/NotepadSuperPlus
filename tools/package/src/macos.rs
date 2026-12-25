//! An application bundle in a disk image.

use crate::{EXE, ID, Job, NAME, VERSION, copy, fill, run, types, write};
use nsp_icons::{Look, Res, draw, each_type, icns, kinds};
use std::fmt::Write as _;
use std::fs;

const SIZES: [u32; 5] = [16, 32, 64, 128, 256];

/// One entry per extension, because each has an icon of its own.
fn document_types() -> String {
    let mut s = String::new();
    for k in kinds() {
        let ext = k.extension;
        let what = types::description(ext);
        // "Alternate" offers the app without taking a type from the program that owns it.
        let rank = if what == "Markdown document" {
            "Default"
        } else {
            "Alternate"
        };
        let _ = write!(
            s,
            "    <dict>
      <key>CFBundleTypeName</key>
      <string>{what}</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>LSHandlerRank</key>
      <string>{rank}</string>
      <key>CFBundleTypeIconFile</key>
      <string>{ext}</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>{ext}</string>
      </array>
    </dict>\n"
        );
    }
    s
}

pub fn package(job: &Job) -> Res<()> {
    // The folder that becomes the disk image: the app, and where to drag it.
    let image = job.stage.join("image");
    let app = image.join(format!("{NAME}.app"));
    let contents = app.join("Contents");
    copy(&job.binary, contents.join("MacOS").join(EXE))?;
    let resources = contents.join("Resources");
    copy(
        job.root.join("assets/icon/notepad-super-plus.icns"),
        resources.join("app.icns"),
    )?;
    each_type(|k| {
        let to = resources.join(format!("{}.icns", k.extension));
        icns(&to, &SIZES, |s| draw::file(k, s, Look::Light))
    })?;
    let plist = fs::read_to_string(job.root.join("packaging/macos/Info.plist"))?;
    let values = [
        ("NAME", NAME),
        ("ID", ID),
        ("EXE", EXE),
        ("VERSION", VERSION),
        ("TYPES", &document_types()),
    ];
    write(contents.join("Info.plist"), fill(&plist, &values))?;
    if !cfg!(target_os = "macos") {
        println!("The bundle is in {}. The rest needs a Mac.", app.display());
        return Ok(());
    }

    // Without a certificate this is a signature in name only, but Apple's processors
    // refuse to start programs that have none. Set one to sign for real.
    let identity = std::env::var("CODESIGN_IDENTITY").unwrap_or_else(|_| "-".into());
    let mut sign: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"--force", &"--sign", &identity];
    if identity != "-" {
        sign.extend([&"--options=runtime" as &dyn AsRef<_>, &"--timestamp"]);
    }
    sign.push(&app);
    run("codesign", &sign)?;
    run("codesign", &[&"--verify", &"--strict", &app])?;
    run("ln", &[&"-s", &"/Applications", &image])?;
    let out = job
        .dist
        .join(format!("{EXE}-{VERSION}-macos-universal.dmg"));
    run(
        "hdiutil",
        &[
            &"create",
            &"-quiet",
            &"-ov",
            &"-format",
            &"UDZO",
            &"-volname",
            &NAME,
            &"-srcfolder",
            &image,
            &out,
        ],
    )
}
