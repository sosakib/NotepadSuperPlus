//! Which documents were open, where the caret was, and which view was active.
//!
//! Kept apart from the settings on purpose: settings are stated preferences, a session is
//! disposable machine state, and losing one must never take the other with it.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::storage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "session.json";
/// Restoring hundreds of tabs would make startup worse than losing the session.
pub const MAX_TABS: usize = 50;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    #[default]
    Source,
    Preview,
    Split,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionTab {
    pub path: PathBuf,
    /// Both start at 1.
    pub line: usize,
    pub column: usize,
}

impl Default for SessionTab {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            line: 1,
            column: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: Option<usize>,
    #[serde(deserialize_with = "lenient_view_mode")]
    pub view_mode: ViewMode,
    pub workspace: Option<PathBuf>,
}

/// An unknown view mode costs the view mode, not the whole session.
fn lenient_view_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ViewMode, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

impl Session {
    /// Loads the session and drops what can no longer be restored. The pruned version is
    /// written back, or a deleted file would reopen by itself if its path came back.
    pub fn load(data_dir: &Path) -> Self {
        let raw: Self =
            storage::load_or_default(&data_dir.join(FILE_NAME), |t| serde_json::from_str(t));
        let session = raw.clone().pruned();
        if session != raw
            && let Err(e) = session.save(data_dir)
        {
            tracing::warn!(error = %e, "could not rewrite the pruned session");
        }
        session
    }

    pub fn save(&self, data_dir: &Path) -> NspResult<()> {
        // Not pruned on the way out: a network drive may be briefly offline, and
        // dropping its tabs here would lose them for good.
        let mut s = self.clone();
        s.tabs.truncate(MAX_TABS);
        s.active = s.active.map(|i| i.min(s.tabs.len().saturating_sub(1)));
        if s.tabs.is_empty() {
            s.active = None;
        }
        let text = serde_json::to_string_pretty(&s).map_err(|e| {
            NspError::new(ErrorCode::Io, format!("Could not write the session: {e}"))
        })?;
        storage::store(&data_dir.join(FILE_NAME), &text)
    }

    fn pruned(mut self) -> Self {
        let active = self
            .active
            .and_then(|i| self.tabs.get(i))
            .map(|t| t.path.clone());
        self.tabs.retain(|t| t.path.is_file());
        self.tabs.truncate(MAX_TABS);
        for t in &mut self.tabs {
            t.line = t.line.max(1);
            t.column = t.column.max(1);
        }
        // Found again by path, because removing earlier tabs shifts the index.
        self.active = active
            .and_then(|p| self.tabs.iter().position(|t| t.path == p))
            .or((!self.tabs.is_empty()).then_some(0));
        self.workspace = self.workspace.filter(|w| w.is_dir());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{TempDir, tempdir};

    fn file(d: &TempDir, name: &str) -> PathBuf {
        let p = d.path().join(name);
        fs::write(&p, "# hello").unwrap();
        p
    }

    fn tab(path: &Path, line: usize) -> SessionTab {
        SessionTab {
            path: path.to_path_buf(),
            line,
            column: 1,
        }
    }

    #[test]
    fn missing_or_invalid_files_start_fresh() {
        let d = tempdir().unwrap();
        assert_eq!(Session::load(d.path()), Session::default());
        fs::write(d.path().join(FILE_NAME), "{ not json").unwrap();
        assert_eq!(Session::load(d.path()), Session::default());
    }

    #[test]
    fn round_trips() {
        let d = tempdir().unwrap();
        let s = Session {
            tabs: vec![tab(&file(&d, "a.md"), 42)],
            active: Some(0),
            view_mode: ViewMode::Split,
            workspace: Some(d.path().to_path_buf()),
        };
        s.save(d.path()).unwrap();
        assert_eq!(Session::load(d.path()), s);
    }

    #[test]
    fn active_follows_its_tab_when_missing_files_are_dropped() {
        let d = tempdir().unwrap();
        let b = file(&d, "b.md");
        Session {
            tabs: vec![tab(&d.path().join("gone.md"), 1), tab(&b, 7)],
            active: Some(1),
            workspace: Some(d.path().join("gone")),
            ..Session::default()
        }
        .save(d.path())
        .unwrap();
        let s = Session::load(d.path());
        assert_eq!((s.active, s.tabs.len()), (Some(0), 1));
        assert_eq!((&s.tabs[0].path, s.tabs[0].line), (&b, 7));
        assert_eq!(s.workspace, None);
        // The pruning reached the disk.
        let text = fs::read_to_string(d.path().join(FILE_NAME)).unwrap();
        assert!(!text.contains("gone"));
    }

    #[test]
    fn an_unknown_view_mode_keeps_the_tabs() {
        let d = tempdir().unwrap();
        let a = file(&d, "a.md");
        let json = serde_json::json!({"tabs": [{"path": a}], "active": 0, "viewMode": "hologram"});
        fs::write(d.path().join(FILE_NAME), json.to_string()).unwrap();
        let s = Session::load(d.path());
        assert_eq!((s.view_mode, s.tabs.len()), (ViewMode::Source, 1));
    }

    #[test]
    fn caps_restored_tabs() {
        let d = tempdir().unwrap();
        let a = file(&d, "a.md");
        Session {
            tabs: vec![tab(&a, 1); MAX_TABS + 20],
            active: Some(MAX_TABS + 10),
            ..Session::default()
        }
        .save(d.path())
        .unwrap();
        assert_eq!(Session::load(d.path()).tabs.len(), MAX_TABS);
    }
}
