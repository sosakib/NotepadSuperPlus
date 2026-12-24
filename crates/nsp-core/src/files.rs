//! Reading and saving documents.
//!
//! Saving is atomic: the new content goes to a temporary file beside the target, is
//! flushed to the device, and then replaces the target in one step. A crash or a full
//! disk leaves the old file intact.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::text_codec::{self, LineEnding, TextEncoding};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Largest file opened as text.
pub const MAX_BYTES: u64 = 512 * 1024 * 1024;
pub const TEMP_PREFIX: &str = ".nsp-tmp-";

static WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// What a file looked like the last time we read or wrote it. Two equal stamps mean the
/// file has not been touched since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl DiskStamp {
    pub fn of(path: &Path) -> Option<Self> {
        fs::metadata(path).ok().map(|m| Self::from_meta(&m))
    }

    fn from_meta(meta: &fs::Metadata) -> Self {
        Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedFile {
    /// Canonical absolute path.
    pub path: PathBuf,
    /// Text as the editor holds it.
    pub text: String,
    pub encoding: TextEncoding,
    pub eol: LineEnding,
    /// The file can't be written, or it could not be decoded exactly.
    pub readonly: bool,
    pub lossy: bool,
    pub stamp: DiskStamp,
}

/// Canonicalises an existing path, without the `\\?\` prefix on Windows.
pub fn canonical(path: &Path) -> NspResult<PathBuf> {
    dunce::canonicalize(path).map_err(|e| NspError::io(path, &e))
}

/// Resolves a path that may not exist yet. Symbolic links are followed, so saving
/// through a link updates its target and leaves the link in place.
pub fn canonical_for_write(path: &Path) -> NspResult<PathBuf> {
    if path.exists() {
        return canonical(path);
    }
    let name = path
        .file_name()
        .ok_or_else(|| NspError::invalid_input("That path has no file name."))?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    Ok(canonical(parent)?.join(name))
}

pub fn read(path: &Path) -> NspResult<LoadedFile> {
    let path = canonical(path)?;
    let io_err = |e: io::Error| NspError::io(&path, &e);
    let before = fs::metadata(&path).map_err(io_err)?;
    // Checked before opening: opening a named pipe for reading would block forever.
    if !before.is_file() {
        return Err(NspError::at(
            ErrorCode::InvalidInput,
            "That isn't a regular file.",
            &path,
        ));
    }
    if before.len() > MAX_BYTES {
        return Err(too_large(&path));
    }
    let mut file = File::open(&path).map_err(io_err)?;
    let meta = file.metadata().map_err(io_err)?;
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    // `take` keeps the limit honest if the file grows while it is being read.
    (&mut file)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_err)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(too_large(&path));
    }
    if text_codec::looks_binary(&bytes) {
        return Err(NspError::at(
            ErrorCode::Binary,
            "This looks like a binary file, so it can't be opened as text.",
            &path,
        ));
    }

    let decoded = text_codec::decode(bytes);
    let eol = LineEnding::detect(&decoded.text);
    Ok(LoadedFile {
        text: eol.to_buffer(decoded.text),
        encoding: decoded.encoding,
        eol,
        readonly: decoded.lossy || meta.permissions().readonly(),
        lossy: decoded.lossy,
        stamp: DiskStamp::from_meta(&meta),
        path,
    })
}

fn too_large(path: &Path) -> NspError {
    NspError::at(
        ErrorCode::TooLarge,
        "This file is larger than 512 MB, which is the most the editor will open.",
        path,
    )
}

/// How to treat a file that changed on disk since it was loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// Refuse to save unless the file still matches this stamp.
    Unchanged(DiskStamp),
    /// Save regardless: the user chose this destination or chose to overwrite.
    Anything,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    pub stamp: DiskStamp,
}

/// Encodes and saves a document atomically.
pub fn save(
    path: &Path,
    buffer: &str,
    encoding: TextEncoding,
    eol: LineEnding,
    expect: Expect,
) -> NspResult<Saved> {
    let path = canonical_for_write(path)?;
    let bytes = text_codec::encode(&eol.from_buffer(buffer), encoding)?;
    if let Expect::Unchanged(stamp) = expect
        // A missing file is not a conflict: there is nothing to overwrite.
        && DiskStamp::of(&path).is_some_and(|now| now != stamp)
    {
        return Err(NspError::at(
            ErrorCode::Conflict,
            "This file changed on disk after you opened it.",
            &path,
        ));
    }
    write_atomic(&path, &bytes)?;
    let stamp = DiskStamp::of(&path)
        .ok_or_else(|| NspError::at(ErrorCode::Io, "The saved file disappeared.", &path))?;
    Ok(Saved { path, stamp })
}

/// Replaces `path` with `bytes` in one step, keeping its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> NspResult<()> {
    let existing = match fs::metadata(path) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(NspError::io(path, &e)),
    };
    // A rename only needs permission on the folder, so on Unix it would happily
    // replace a file the user marked read only.
    if existing
        .as_ref()
        .is_some_and(|m| m.permissions().readonly())
    {
        return Err(NspError::at(
            ErrorCode::AccessDenied,
            "This file is read only. Use Save As to keep your changes somewhere else.",
            path,
        ));
    }
    let dir = path
        .parent()
        .ok_or_else(|| NspError::invalid_input("That path has no parent folder."))?;
    let (temp, mut file) = create_temp(dir)?;
    let result = (|| {
        if let Some(meta) = &existing {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp.0, path)
    })();
    // Dropping `temp` removes the file; after a successful rename it no longer exists.
    drop(temp);
    result.map_err(|e| NspError::io(path, &e))?;
    // Makes the rename itself durable. Windows has no equivalent for folders.
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Removes the temporary file on every path out of a save, including errors.
struct TempPath(PathBuf);

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn create_temp(dir: &Path) -> NspResult<(TempPath, File)> {
    loop {
        let path = dir.join(format!(
            "{TEMP_PREFIX}{}-{}",
            std::process::id(),
            WRITE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((TempPath(path), file)),
            // Left behind by a crashed process that had the same id.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(NspError::io(dir, &e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn save_as_loaded(f: &LoadedFile) -> NspResult<Saved> {
        save(
            &f.path,
            &f.text,
            f.encoding,
            f.eol,
            Expect::Unchanged(f.stamp),
        )
    }

    #[test]
    fn open_then_save_never_changes_a_byte() {
        let dir = tempdir().unwrap();
        for (i, bytes) in [
            &b"# Hi\nline\n"[..],
            b"a\r\nb\r\n",
            b"a\r\nb\nmixed\r\n",
            b"\xEF\xBB\xBFh\xC3\xA9llo",
            b"\xFF\xFEa\x00\r\x00\n\x00",
            b"caf\xE9\n",
            b"",
        ]
        .into_iter()
        .enumerate()
        {
            let p = dir.path().join(format!("{i}.md"));
            fs::write(&p, bytes).unwrap();
            save_as_loaded(&read(&p).unwrap()).unwrap();
            assert_eq!(fs::read(&p).unwrap(), bytes, "case {i}");
        }
    }

    #[test]
    fn crlf_is_hidden_from_the_editor() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("a.md");
        fs::write(&p, "a\r\nb\r\n").unwrap();
        let f = read(&p).unwrap();
        assert_eq!((f.text.as_str(), f.eol), ("a\nb\n", LineEnding::CrLf));
    }

    #[test]
    fn rejects_binary_and_folders() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("bin");
        fs::write(&p, [0u8, 1, 2, 3, 0]).unwrap();
        assert_eq!(read(&p).unwrap_err().code, ErrorCode::Binary);
        assert_eq!(read(dir.path()).unwrap_err().code, ErrorCode::InvalidInput);
        assert_eq!(
            read(&dir.path().join("none")).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    /// Regression from v1: a save overwrote edits made by another program.
    #[test]
    fn refuses_to_overwrite_outside_changes() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("a.md");
        fs::write(&p, "one").unwrap();
        let f = read(&p).unwrap();
        fs::write(&p, "changed elsewhere").unwrap();
        assert_eq!(save_as_loaded(&f).unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read_to_string(&p).unwrap(), "changed elsewhere");
        save(&p, "mine", f.encoding, f.eol, Expect::Anything).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "mine");
    }

    #[test]
    fn saving_a_deleted_file_recreates_it() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("a.md");
        fs::write(&p, "one").unwrap();
        let f = read(&p).unwrap();
        fs::remove_file(&p).unwrap();
        save_as_loaded(&f).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "one");
    }

    #[test]
    fn read_only_files_are_not_replaced() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("a.md");
        fs::write(&p, "keep").unwrap();
        let mut perm = fs::metadata(&p).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&p, perm.clone()).unwrap();
        let f = read(&p).unwrap();
        assert!(f.readonly);
        assert_eq!(
            save_as_loaded(&f).unwrap_err().code,
            ErrorCode::AccessDenied
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_unix_permissions_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let p = dir.path().join("run.sh");
        fs::write(&p, "echo").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o750)).unwrap();
        let link = dir.path().join("link.sh");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        save(
            &link,
            "echo hi",
            TextEncoding::Utf8,
            LineEnding::Lf,
            Expect::Anything,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "echo hi");
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o750
        );
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[test]
    fn no_temporary_file_is_left_behind() {
        let dir = tempdir().unwrap();
        write_atomic(&dir.path().join("ok.md"), b"x").unwrap();
        // Renaming a file over a folder fails after the temporary file was written.
        let blocked = dir.path().join("folder");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("x"), "x").unwrap();
        assert!(write_atomic(&blocked, b"x").is_err());
        let left = fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with(TEMP_PREFIX)
            })
            .count();
        assert_eq!(left, 0);
    }

    #[test]
    fn concurrent_saves_in_one_folder_dont_collide() {
        let dir = tempdir().unwrap();
        std::thread::scope(|s| {
            for i in 0..8 {
                let p = dir.path().join(format!("f{i}.md"));
                s.spawn(move || write_atomic(&p, format!("content {i}").as_bytes()).unwrap());
            }
        });
        for i in 0..8 {
            let got = fs::read_to_string(dir.path().join(format!("f{i}.md"))).unwrap();
            assert_eq!(got, format!("content {i}"));
        }
    }
}
