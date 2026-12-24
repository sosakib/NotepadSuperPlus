//! Builds the installers from a finished release build.
//!
//!     cargo build --release
//!     cargo run --release -p nsp-package -- linux | windows | macos [BINARY]
//!
//! The results land in `dist/`. What a file type is called, looks like and belongs to all
//! comes from `crates/nsp-app/assets/filetypes.txt`, so the systems cannot drift apart.

mod linux;
mod macos;
mod types;
mod windows;

use nsp_icons::Res;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NAME: &str = "Notepad Super Plus";
pub const ID: &str = "app.notepadsuperplus";
pub const EXE: &str = "notepad-super-plus";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SUMMARY: &str = "Editor for Markdown, notes and code";

pub struct Job {
    pub root: PathBuf,
    /// The program itself.
    pub binary: PathBuf,
    /// Where the finished files go.
    pub dist: PathBuf,
    /// An empty folder to work in.
    pub stage: PathBuf,
}

/// Runs a program and fails with its name if it does.
pub fn run(program: impl AsRef<Path>, args: &[&dyn AsRef<OsStr>]) -> Res<()> {
    let program = program.as_ref();
    let status = Command::new(program)
        .args(args.iter().map(|a| a.as_ref()))
        .status()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} failed: {status}", program.display()).into())
    }
}

pub fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> Res<()> {
    let path = path.as_ref();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()).into())
}

/// Copies a file, making the folders above it.
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Res<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    Ok(())
}

/// Fills in the `@NAMES@` of a template.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(template.to_owned(), |t, (k, v)| {
        t.replace(&format!("@{k}@"), v)
    })
}

fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (system, binary) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [s @ ("linux" | "windows" | "macos")] => (s, None),
        [s @ ("linux" | "windows" | "macos"), b] => (s, Some(PathBuf::from(b))),
        _ => return Err("usage: nsp-package linux|windows|macos [BINARY]".into()),
    };
    let root = nsp_core::files::canonical(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?;
    let exe = if system == "windows" { ".exe" } else { "" };
    let binary = binary.unwrap_or_else(|| root.join(format!("target/release/{EXE}{exe}")));
    if !binary.is_file() {
        return Err(format!("{} is missing, build it first", binary.display()).into());
    }
    let job = Job {
        binary,
        dist: root.join("dist"),
        stage: root.join("target/package").join(system),
        root,
    };
    if job.stage.exists() {
        fs::remove_dir_all(&job.stage)?;
    }
    fs::create_dir_all(&job.stage)?;
    fs::create_dir_all(&job.dist)?;
    match system {
        "linux" => linux::package(&job),
        "windows" => windows::package(&job),
        _ => macos::package(&job),
    }
}
