//! Small state files in the app data folder. Each degrades to its default when it is
//! missing or damaged, so none of them can stop the app from starting.

use crate::error::{NspError, NspResult};
use crate::files::write_atomic;
use std::path::Path;

pub(crate) fn load_or_default<T: Default, E: std::fmt::Display>(
    path: &Path,
    parse: impl FnOnce(&str) -> Result<T, E>,
) -> T {
    let Ok(text) = std::fs::read_to_string(path) else {
        return T::default();
    };
    parse(&text).unwrap_or_else(|e| {
        tracing::warn!(file = %path.display(), error = %e, "unreadable state file, using defaults");
        T::default()
    })
}

pub(crate) fn store(path: &Path, text: &str) -> NspResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| NspError::io(parent, &e))?;
    }
    write_atomic(path, text.as_bytes())
}

/// `true` for a path like `\\server\share`. Touching one can make Windows send the
/// user's credentials to that server, so nothing opens such a path without being asked.
pub fn is_network_path(path: &Path) -> bool {
    let s = path.as_os_str().to_string_lossy();
    let mut c = s.chars();
    let sep = |c: Option<char>| matches!(c, Some('\\' | '/'));
    cfg!(windows) && sep(c.next()) && sep(c.next()) && !s.starts_with(r"\\?\")
}
