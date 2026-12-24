//! Directory listing and file management for the explorer. Deleting always means the
//! system trash; nothing here removes a user's file for good.

use crate::error::{ErrorCode, NspError, NspResult};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub hidden: bool,
}

impl Entry {
    fn new(path: PathBuf, is_dir: bool) -> Self {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Self {
            hidden: name.starts_with('.'),
            name,
            path,
            is_dir,
        }
    }
}

/// Lists one level: folders first, then files, each sorted without regard to case.
pub fn list_dir(dir: &Path) -> NspResult<Vec<Entry>> {
    let mut entries: Vec<Entry> = fs::read_dir(dir)
        .map_err(|e| NspError::io(dir, &e))?
        .flatten()
        .filter(|e| {
            !e.file_name()
                .to_string_lossy()
                .starts_with(crate::files::TEMP_PREFIX)
        })
        .map(|e| {
            let path = e.path();
            // The entry already knows its type; only links need another lookup.
            let is_dir = match e.file_type() {
                Ok(t) if t.is_symlink() => path.is_dir(),
                Ok(t) => t.is_dir(),
                Err(_) => false,
            };
            Entry::new(path, is_dir)
        })
        .collect();
    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

/// Rejects names Windows can't represent, on every system, so a folder of notes can be
/// synced between machines without surprises.
pub fn validate_name(name: &str) -> NspResult<()> {
    if matches!(name.trim(), "" | "." | "..") {
        return Err(NspError::invalid_input("Enter a name."));
    }
    if name.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*'])
        || name.chars().any(|c| u32::from(c) < 0x20)
    {
        return Err(NspError::invalid_input(
            "Names can't contain \\ / < > : \" | ? * or control characters.",
        ));
    }
    if name.ends_with(['.', ' ']) {
        return Err(NspError::invalid_input(
            "Names can't end with a dot or a space.",
        ));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
    {
        return Err(NspError::invalid_input(format!(
            "\"{name}\" is a reserved name on Windows."
        )));
    }
    Ok(())
}

fn exists_error(path: &Path) -> NspError {
    NspError::at(
        ErrorCode::InvalidInput,
        "Something with that name already exists.",
        path,
    )
}

fn create_error(path: &Path, e: &io::Error) -> NspError {
    if e.kind() == ErrorKind::AlreadyExists {
        exists_error(path)
    } else {
        NspError::io(path, e)
    }
}

/// Creates an empty file or folder. Never truncates something that is already there.
pub fn create(dir: &Path, name: &str, is_dir: bool) -> NspResult<PathBuf> {
    validate_name(name)?;
    let target = dir.join(name);
    if is_dir {
        fs::create_dir(&target)
    } else {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map(drop)
    }
    .map_err(|e| create_error(&target, &e))?;
    Ok(target)
}

/// Renames in place, refusing to replace anything else.
pub fn rename(from: &Path, new_name: &str) -> NspResult<PathBuf> {
    validate_name(new_name)?;
    let parent = from
        .parent()
        .ok_or_else(|| NspError::invalid_input("That can't be renamed."))?;
    let target = parent.join(new_name);
    if target == from {
        return Ok(target);
    }
    if fs::symlink_metadata(&target).is_ok() && !is_case_change(from, &target, parent) {
        return Err(exists_error(&target));
    }
    fs::rename(from, &target).map_err(|e| NspError::io(from, &e))?;
    Ok(target)
}

/// On a file system that ignores case, renaming `notes.md` to `Notes.md` finds the file
/// itself in the way. That is the only collision to ignore. Version 1 compared the names
/// without case on every system, so on Linux renaming `a.md` to `A.md` destroyed an
/// existing `A.md`. Asking the folder what it really contains is right everywhere.
fn is_case_change(from: &Path, target: &Path, parent: &Path) -> bool {
    let same = matches!((from.canonicalize(), target.canonicalize()), (Ok(a), Ok(b)) if a == b);
    let separate_entry = fs::read_dir(parent).is_ok_and(|mut it| {
        it.any(|e| e.is_ok_and(|e| Some(e.file_name().as_os_str()) == target.file_name()))
    });
    same && !separate_entry
}

/// Moves a file or folder to the system trash.
pub fn trash(path: &Path) -> NspResult<()> {
    trash::delete(path).map_err(|e| {
        NspError::at(
            ErrorCode::Io,
            format!("Could not move it to the trash: {e}"),
            path,
        )
    })
}

/// Copies a file beside itself as "name copy.ext", then "name copy 2.ext" and so on.
pub fn duplicate(path: &Path) -> NspResult<PathBuf> {
    if fs::metadata(path)
        .map_err(|e| NspError::io(path, &e))?
        .is_dir()
    {
        return Err(NspError::invalid_input("Folders can't be duplicated yet."));
    }
    let target = claim_sibling(path)?;
    // This can only overwrite the empty placeholder claimed on the line above.
    fs::copy(path, &target).map_err(|e| {
        let _ = fs::remove_file(&target);
        NspError::io(path, &e)
    })?;
    Ok(target)
}

fn claim_sibling(path: &Path) -> NspResult<PathBuf> {
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let stem = part(path.file_stem());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1u32.. {
        let number = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let candidate = path.with_file_name(format!("{stem} copy{number}{ext}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(NspError::io(&candidate, &e)),
        }
    }
    Err(NspError::invalid_input("Too many copies already exist."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn lists_folders_first_ignoring_case() {
        let d = tempdir().unwrap();
        for f in ["b.md", "A.md", ".hidden", ".nsp-tmp-1-1"] {
            fs::write(d.path().join(f), "").unwrap();
        }
        fs::create_dir(d.path().join("zeta")).unwrap();
        let got = list_dir(d.path()).unwrap();
        let names: Vec<_> = got.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["zeta", ".hidden", "A.md", "b.md"]);
        assert!(got[0].is_dir && got[1].hidden);
    }

    #[test]
    fn rejects_bad_names() {
        for bad in [
            "", " ", ".", "..", "a/b.md", "a\\b", "a<b.md", "a?.md", "con", "CON.md", "NUL.txt",
            "lpt9.md", "note.", "note ", "a\u{7}b",
        ] {
            assert!(validate_name(bad).is_err(), "{bad:?}");
        }
        for good in [
            "note.md",
            ".gitignore",
            "COM0",
            "com10.txt",
            "console.md",
            "আমি.md",
        ] {
            assert!(validate_name(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn create_never_truncates() {
        let d = tempdir().unwrap();
        fs::write(d.path().join("a.md"), "keep me").unwrap();
        assert!(create(d.path(), "a.md", false).is_err());
        assert!(create(d.path(), "a.md", true).is_err());
        assert_eq!(
            fs::read_to_string(d.path().join("a.md")).unwrap(),
            "keep me"
        );
        assert!(create(d.path(), "b", true).unwrap().is_dir());
    }

    #[test]
    fn rename_never_overwrites() {
        let d = tempdir().unwrap();
        let (a, b) = (d.path().join("a.md"), d.path().join("b.md"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        assert!(rename(&a, "b.md").is_err());
        assert_eq!(fs::read_to_string(&b).unwrap(), "b");
        let c = rename(&a, "c.md").unwrap();
        assert!(c.exists() && !a.exists());
    }

    /// Regression from v1, which lost `A.md` here on case sensitive file systems.
    #[test]
    fn rename_that_only_changes_case() {
        let d = tempdir().unwrap();
        let lower = d.path().join("a.md");
        fs::write(&lower, "lower").unwrap();
        let sensitive = !d.path().join("A.md").exists();
        if sensitive {
            fs::write(d.path().join("A.md"), "upper").unwrap();
            assert!(rename(&lower, "A.md").is_err());
            assert_eq!(fs::read_to_string(d.path().join("A.md")).unwrap(), "upper");
        } else {
            rename(&lower, "A.md").unwrap();
            assert_eq!(list_dir(d.path()).unwrap()[0].name, "A.md");
        }
    }

    #[test]
    fn duplicates_with_a_counting_suffix() {
        let d = tempdir().unwrap();
        let p = d.path().join("doc.md");
        fs::write(&p, "hello").unwrap();
        assert!(duplicate(&p).unwrap().ends_with("doc copy.md"));
        let second = duplicate(&p).unwrap();
        assert!(second.ends_with("doc copy 2.md"));
        assert_eq!(fs::read_to_string(second).unwrap(), "hello");
    }
}
