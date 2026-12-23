//! One open document.

use crate::editor::EditorView;
use crate::preview::Preview;
use nsp_core::buffer::Buffer;
use nsp_core::files::{DiskStamp, Expect, LoadedFile};
use nsp_core::language;
use nsp_core::markdown::{Rendered, Stats};
use nsp_core::text_codec::{LineEnding, TextEncoding};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Doc {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub title: String,
    pub buf: Buffer,
    pub view: EditorView,
    pub preview: Preview,
    pub encoding: TextEncoding,
    pub eol: LineEnding,
    pub stamp: Option<DiskStamp>,
    pub readonly: bool,
    /// Bytes that are not text in any known encoding were replaced on loading. Saving
    /// over the file would destroy them.
    pub lossy: bool,
    /// The file changed on disk while there were unsaved changes here.
    pub conflict: bool,
    pub saving: bool,
    /// Asked for while a save was running: where to, if not over the same file, and what
    /// must be there.
    pub next_save: Option<(Option<PathBuf>, Expect)>,
    pub close_after_save: bool,
    pub rendered: Option<Arc<Rendered>>,
    pub stats: Option<Stats>,
    /// Revision last sent to the renderer.
    pub sent: Option<u64>,
    pub draft_key: String,
    /// State of the text in the recovery copy.
    pub drafted: Option<u64>,
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
        .into_owned()
}

impl Doc {
    pub fn untitled(id: u64, title: String, text: &str) -> Self {
        let mut buf = Buffer::new(text);
        let view = EditorView::new(&mut buf);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        Self {
            id,
            path: None,
            title,
            buf,
            view,
            preview: Preview::default(),
            encoding: TextEncoding::Utf8,
            eol: LineEnding::native(),
            stamp: None,
            readonly: false,
            lossy: false,
            conflict: false,
            saving: false,
            next_save: None,
            close_after_save: false,
            rendered: None,
            stats: None,
            sent: None,
            draft_key: format!("{now:x}-{id}"),
            drafted: None,
        }
    }

    pub fn opened(id: u64, file: LoadedFile) -> Self {
        let mut d = Self::untitled(id, file_name(&file.path), &file.text);
        d.path = Some(file.path);
        d.encoding = file.encoding;
        d.eol = file.eol;
        d.stamp = Some(file.stamp);
        d.readonly = file.readonly;
        d.lossy = file.lossy;
        d
    }

    /// Takes over what is on disk now, as one step that can be undone.
    pub fn reload(&mut self, file: LoadedFile) {
        self.buf.replace_all(&file.text);
        self.buf.mark_saved(self.buf.state());
        self.encoding = file.encoding;
        self.eol = file.eol;
        self.stamp = Some(file.stamp);
        self.readonly = file.readonly;
        self.lossy = file.lossy;
        self.conflict = false;
    }

    pub fn is_markdown(&self) -> bool {
        language::is_markdown(&self.title)
    }

    pub fn is_dirty(&self) -> bool {
        self.buf.is_dirty()
    }

    /// Never saved, never typed in: can be replaced without anyone missing it.
    pub fn is_blank(&self) -> bool {
        self.path.is_none() && !self.is_dirty() && self.buf.len_chars() == 0
    }

    pub fn folder(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }
}
