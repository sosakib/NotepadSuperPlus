//! Notices files that change outside the app.
//!
//! Folders are watched, never single files. Most programs save by replacing the file, and
//! a watch on the file itself would follow the discarded one and go silent after the first
//! outside edit. Only the folders in use are watched: those with an open document and
//! those expanded in the explorer, so a workspace with a huge `node_modules` costs nothing.

use crate::error::{ErrorCode, NspError, NspResult};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub struct FolderWatcher {
    inner: RecommendedWatcher,
    dirs: BTreeSet<PathBuf>,
}

impl FolderWatcher {
    /// `on_change` runs on a background thread with every path that may have changed.
    pub fn new(on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> NspResult<Self> {
        let inner = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            match event {
                // Reading a file is not a change.
                Ok(e) if matches!(e.kind, EventKind::Access(_)) => {}
                Ok(e) => on_change(e.paths),
                Err(e) => tracing::warn!(error = %e, "file watcher"),
            }
        })
        .map_err(|e| NspError::new(ErrorCode::Io, format!("Could not watch for changes: {e}")))?;
        Ok(Self {
            inner,
            dirs: BTreeSet::new(),
        })
    }

    /// Makes the watched set equal to `wanted`.
    pub fn watch_only(&mut self, wanted: &BTreeSet<PathBuf>) {
        if *wanted == self.dirs {
            return;
        }
        for gone in self.dirs.difference(wanted) {
            let _ = self.inner.unwatch(gone);
        }
        let mut now = BTreeSet::new();
        for dir in wanted {
            let ok = self.dirs.contains(dir)
                || self
                    .inner
                    .watch(dir, RecursiveMode::NonRecursive)
                    .inspect_err(|e| tracing::warn!(dir = %dir.display(), error = %e, "watch"))
                    .is_ok();
            if ok {
                now.insert(dir.clone());
            }
        }
        self.dirs = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn keeps_reporting_after_a_file_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let root = crate::files::canonical(d.path()).unwrap();
        let p = root.join("a.md");
        std::fs::write(&p, "1").unwrap();
        let (tx, rx) = mpsc::channel();
        let mut w = FolderWatcher::new(move |paths| {
            let _ = tx.send(paths);
        })
        .unwrap();
        w.watch_only(&BTreeSet::from([root]));
        // Version 1 heard the first replacement and missed the second.
        for text in ["22", "333"] {
            crate::files::write_atomic(&p, text.as_bytes()).unwrap();
            let heard = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(5)).ok())
                .any(|paths| paths.contains(&p));
            assert!(heard, "no event for {text}");
            while rx.recv_timeout(Duration::from_millis(100)).is_ok() {}
        }
    }
}
