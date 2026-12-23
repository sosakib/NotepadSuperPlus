//! Crash recovery. Unsaved buffers are copied into the app data folder while they are
//! being edited and removed when they are saved, closed or discarded. Whatever is still
//! there at startup is work that a crash or power cut would have destroyed.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::files::DiskStamp;
use crate::storage;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    /// The file this text belongs to, or `None` for one that was never saved.
    pub path: Option<PathBuf>,
    pub title: String,
    pub text: String,
    /// The version of the file the text was based on.
    #[serde(default)]
    pub stamp: Option<DiskStamp>,
}

pub struct DraftStore {
    dir: PathBuf,
}

impl DraftStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("drafts"),
        }
    }

    fn file(&self, key: &str) -> PathBuf {
        debug_assert!(key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        self.dir.join(format!("{key}.json"))
    }

    pub fn write(&self, key: &str, draft: &Draft) -> NspResult<()> {
        let text = serde_json::to_string(draft).map_err(|e| {
            NspError::new(
                ErrorCode::Io,
                format!("Could not write a recovery copy: {e}"),
            )
        })?;
        storage::store(&self.file(key), &text)?;
        // Drafts can hold private text; keep other accounts out.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }

    pub fn remove(&self, key: &str) {
        let _ = fs::remove_file(self.file(key));
    }

    /// Every readable draft with its key, oldest first. Unreadable ones stay on disk.
    pub fn load_all(&self) -> Vec<(String, Draft)> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let key = path.file_stem()?.to_str()?.to_owned();
                (path.extension()? == "json").then_some(())?;
                let draft = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
                Some((e.metadata().ok()?.modified().ok(), key, draft))
            })
            .collect();
        found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        found.into_iter().map(|(_, k, d)| (k, d)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_survive_until_removed() {
        let d = tempfile::tempdir().unwrap();
        let store = DraftStore::new(d.path());
        assert!(store.load_all().is_empty());
        let draft = Draft {
            path: None,
            title: "Untitled-1.md".into(),
            text: "unsaved\nআমি".into(),
            stamp: Some(DiskStamp {
                modified: Some(std::time::SystemTime::now()),
                len: 3,
            }),
        };
        store.write("1-1", &draft).unwrap();
        fs::write(d.path().join("drafts/bad.json"), "{").unwrap();
        assert_eq!(store.load_all(), vec![("1-1".to_string(), draft)]);
        store.remove("1-1");
        assert!(store.load_all().is_empty());
        assert!(d.path().join("drafts/bad.json").exists());
    }
}
