//! Keeps the app to one window: a second start hands its files to the first and leaves.

use interprocess::local_socket::{
    GenericFilePath, Listener, ListenerOptions, Name, Stream, ToFsName, prelude::*,
};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const LIMIT: u64 = 1024 * 1024;

fn name(data_dir: &Path) -> io::Result<Name<'static>> {
    #[cfg(windows)]
    {
        use std::hash::{Hash, Hasher};
        // The data folder is private to the account, so its path tells accounts apart.
        let mut h = std::hash::DefaultHasher::new();
        data_dir.hash(&mut h);
        let pipe = format!(r"\\.\pipe\app.notepadsuperplus-{:016x}", h.finish());
        pipe.to_fs_name::<GenericFilePath>()
    }
    #[cfg(not(windows))]
    {
        // A file in the private data folder, so no other account can connect to it.
        data_dir
            .join("instance.sock")
            .to_fs_name::<GenericFilePath>()
    }
}

/// Hands the paths to a running instance. False when there is none.
pub fn hand_over(data_dir: &Path, paths: &[PathBuf]) -> bool {
    let send = || -> io::Result<()> {
        let mut s = Stream::connect(name(data_dir)?)?;
        // The first separator is there even without a path. Windows forgets a connection
        // that ends before anyone has listened, unless something is waiting to be read.
        let mut list = String::from("\0");
        for p in paths {
            list.push_str(&p.to_string_lossy());
            list.push('\0');
        }
        s.write_all(list.as_bytes())?;
        s.flush()
    };
    send()
        .inspect_err(|e| tracing::debug!("no running instance: {e}"))
        .is_ok()
}

pub fn listen(data_dir: &Path) -> io::Result<Listener> {
    std::fs::create_dir_all(data_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o700))?;
    }
    ListenerOptions::new()
        .name(name(data_dir)?)
        // Left over from a crash: connecting to it has just failed.
        .try_overwrite(true)
        .create_sync()
}

/// Calls `on_paths` for every later start, on a thread of its own.
pub fn serve(listener: Listener, on_paths: impl Fn(Vec<PathBuf>) + Send + 'static) {
    let run = move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { continue };
            let mut text = String::new();
            if conn.take(LIMIT).read_to_string(&mut text).is_ok() {
                let paths = text.split('\0').filter(|s| !s.is_empty());
                on_paths(
                    paths
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                        .collect(),
                );
            }
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("instance".into())
        .spawn(run)
    {
        tracing::warn!("other starts won't reach this window: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn a_second_start_reaches_the_first() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!hand_over(dir.path(), &[]));
        let (tx, rx) = channel();
        serve(listen(dir.path()).unwrap(), move |p| tx.send(p).unwrap());
        let file = dir.path().join("নোট.md");
        assert!(hand_over(dir.path(), std::slice::from_ref(&file)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), [file]);
        assert!(hand_over(dir.path(), &[]));
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
    }
}
