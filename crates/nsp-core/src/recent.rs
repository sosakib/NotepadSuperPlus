//! Recently opened files, newest first.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::storage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "recent.json";
pub const MAX_FILES: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub files: Vec<PathBuf>,
}

impl Recent {
    pub fn load(data_dir: &Path) -> Self {
        let mut r: Self =
            storage::load_or_default(&data_dir.join(FILE_NAME), |t| serde_json::from_str(t));
        r.files.truncate(MAX_FILES);
        r
    }

    pub fn save(&self, data_dir: &Path) -> NspResult<()> {
        let text = serde_json::to_string_pretty(self).map_err(|e| {
            NspError::new(ErrorCode::Io, format!("Could not write recent files: {e}"))
        })?;
        storage::store(&data_dir.join(FILE_NAME), &text)
    }

    pub fn push(&mut self, path: &Path) {
        self.files.retain(|p| p != path);
        self.files.insert(0, path.to_path_buf());
        self.files.truncate(MAX_FILES);
    }

    pub fn remove(&mut self, path: &Path) {
        self.files.retain(|p| p != path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_duplicates_and_capped() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Recent::load(d.path());
        for i in 0..30 {
            r.push(Path::new(&format!("/f{i}")));
        }
        r.push(Path::new("/f15"));
        assert_eq!(r.files.len(), MAX_FILES);
        assert_eq!(r.files[0], Path::new("/f15"));
        assert_eq!(r.files.iter().filter(|p| p.ends_with("f15")).count(), 1);
        r.save(d.path()).unwrap();
        assert_eq!(Recent::load(d.path()), r);
    }
}
