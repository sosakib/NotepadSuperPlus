//! A Debian package, an AppImage and a plain archive.

use crate::{EXE, ID, Job, NAME, SUMMARY, VERSION, copy, fill, run, types, write};
use nsp_icons::{Look, Res, draw, each_type, kinds, render};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

#[cfg(unix)]
fn executable(path: &Path) -> Res<()> {
    use std::os::unix::fs::PermissionsExt as _;
    Ok(fs::set_permissions(
        path,
        fs::Permissions::from_mode(0o755),
    )?)
}

#[cfg(unix)]
fn link(to: &str, at: &Path) -> Res<()> {
    Ok(std::os::unix::fs::symlink(to, at)?)
}

#[cfg(not(unix))]
fn executable(_: &Path) -> Res<()> {
    Err("Linux packages can't be built on this system".into())
}

#[cfg(not(unix))]
fn link(_: &str, at: &Path) -> Res<()> {
    executable(at)
}

/// The description of the file types, and the extension whose icon stands for each.
fn mime_info(mimes: &BTreeMap<&str, Vec<&str>>) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n",
    );
    for (mime, exts) in mimes {
        let first = exts[0];
        let _ = writeln!(xml, "  <mime-type type=\"{mime}\">");
        let _ = writeln!(xml, "    <comment>{}</comment>", types::description(first));
        let _ = writeln!(xml, "    <icon name=\"nsp-{first}\"/>");
        if *mime != "text/plain" && *mime != "image/svg+xml" {
            xml.push_str("    <sub-class-of type=\"text/plain\"/>\n");
        }
        for e in exts {
            let _ = writeln!(xml, "    <glob pattern=\"*.{e}\"/>");
        }
        if first == "dockerfile" {
            xml.push_str("    <glob pattern=\"Dockerfile\"/>\n");
        }
        xml.push_str("  </mime-type>\n");
    }
    xml + "</mime-info>\n"
}

/// Everything that is the same however the app is installed, below a prefix like `/usr`.
fn tree(job: &Job, prefix: &Path) -> Res<()> {
    let bin = prefix.join("bin").join(EXE);
    copy(&job.binary, &bin)?;
    executable(&bin)?;

    let mut mimes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for k in kinds() {
        let mime = types::mime(k.extension).ok_or("a type without a name")?;
        mimes.entry(mime).or_default().push(k.extension);
    }
    let list: String = mimes.keys().map(|m| format!("{m};")).collect();
    let values = [
        ("ID", ID),
        ("NAME", NAME),
        ("EXE", EXE),
        ("SUMMARY", SUMMARY),
        ("VERSION", VERSION),
        ("MIME", &list),
    ];
    let share = prefix.join("share");
    let from = job.root.join("packaging/linux");
    let desktop = fill(&fs::read_to_string(from.join("app.desktop"))?, &values);
    write(share.join(format!("applications/{ID}.desktop")), desktop)?;
    let meta = fill(&fs::read_to_string(from.join("metainfo.xml"))?, &values);
    write(share.join(format!("metainfo/{ID}.metainfo.xml")), meta)?;
    copy(
        job.root.join("LICENSE"),
        share.join(format!("doc/{EXE}/copyright")),
    )?;
    write(
        share.join(format!("mime/packages/{ID}.xml")),
        mime_info(&mimes),
    )?;

    let icons = share.join("icons/hicolor");
    for size in SIZES {
        fs::create_dir_all(icons.join(format!("{size}x{size}/mimetypes")))?;
    }
    for size in SIZES.into_iter().chain([512]) {
        let dir = icons.join(format!("{size}x{size}/apps"));
        fs::create_dir_all(&dir)?;
        render(&draw::app(size, false, Look::Light), size)?.save(dir.join(format!("{ID}.png")))?;
    }
    let shown: Vec<_> = mimes.values().map(|e| e[0]).collect();
    each_type(|k| {
        if shown.contains(&k.extension) {
            for size in SIZES {
                let to = format!("{size}x{size}/mimetypes/nsp-{}.png", k.extension);
                render(&draw::file(k, size, Look::Light), size)?.save(icons.join(to))?;
            }
        }
        Ok(())
    })
}

fn folder_size(dir: &Path) -> Res<u64> {
    let mut sum = 0;
    for e in fs::read_dir(dir)? {
        let e = e?;
        let m = e.metadata()?;
        sum += if m.is_dir() {
            folder_size(&e.path())?
        } else {
            m.len()
        };
    }
    Ok(sum)
}

fn deb(job: &Job, arch: &str) -> Res<()> {
    let root = job.stage.join("deb");
    tree(job, &root.join("usr"))?;
    let size = (folder_size(&root)? / 1024).to_string();
    let control = fs::read_to_string(job.root.join("packaging/linux/control"))?;
    let values = [
        ("EXE", EXE),
        ("VERSION", VERSION),
        ("ARCH", arch),
        ("SIZE", &size),
        ("SUMMARY", SUMMARY),
    ];
    write(root.join("DEBIAN/control"), fill(&control, &values))?;
    let out = job.dist.join(format!("{EXE}_{VERSION}_{arch}.deb"));
    run(
        "dpkg-deb",
        &[&"--root-owner-group", &"-Zxz", &"--build", &root, &out],
    )
}

/// One folder with a script that installs for the current user, for every distribution.
fn archive(job: &Job, machine: &str) -> Res<()> {
    let name = format!("{EXE}-{VERSION}-linux-{machine}");
    let dir = job.stage.join(&name);
    tree(job, &dir)?;
    let script = dir.join("install.sh");
    copy(job.root.join("packaging/linux/install.sh"), &script)?;
    executable(&script)?;
    let out = job.dist.join(format!("{name}.tar.gz"));
    run(
        "tar",
        &[
            &"--owner=0",
            &"--group=0",
            &"-C",
            &job.stage,
            &"-czf",
            &out,
            &name,
        ],
    )
}

fn appimage(job: &Job, machine: &str) -> Res<()> {
    let Some(tool) = std::env::var_os("APPIMAGETOOL") else {
        println!("APPIMAGETOOL is not set, so there is no AppImage");
        return Ok(());
    };
    let dir = job.stage.join("AppDir");
    tree(job, &dir.join("usr"))?;
    link(&format!("usr/bin/{EXE}"), &dir.join("AppRun"))?;
    let desktop = format!("{ID}.desktop");
    link(
        &format!("usr/share/applications/{desktop}"),
        &dir.join(&desktop),
    )?;
    let icon = format!("{ID}.png");
    copy(
        dir.join("usr/share/icons/hicolor/256x256/apps").join(&icon),
        dir.join(&icon),
    )?;
    link(&icon, &dir.join(".DirIcon"))?;
    let out = job.dist.join(format!("{EXE}-{VERSION}-{machine}.AppImage"));
    // Without this the tool downloads whatever the newest runtime is.
    let runtime = std::env::var_os("APPIMAGE_RUNTIME").ok_or("APPIMAGE_RUNTIME is not set")?;
    run(
        Path::new(&tool),
        &[&"--no-appstream", &"--runtime-file", &runtime, &dir, &out],
    )
}

pub fn package(job: &Job) -> Res<()> {
    let machine = std::env::consts::ARCH;
    let arch = match machine {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    deb(job, arch)?;
    archive(job, machine)?;
    appimage(job, machine)
}
