//! Everything Notepad Super Plus does that isn't drawing: files, search, sessions,
//! Markdown, highlighting and the text model. No graphics types appear here, so all of it
//! is tested without a window.

#![forbid(unsafe_code)]

pub mod blocks;
pub mod buffer;
pub mod commands;
pub mod config;
pub mod drafts;
pub mod error;
pub mod export;
pub mod files;
pub mod find;
pub mod folds;
pub mod frontmatter;
pub mod fsops;
pub mod fuzzy;
pub mod highlight;
pub mod language;
pub mod markdown;
mod powershell;
pub mod recent;
pub mod search;
pub mod session;
pub mod storage;
pub mod text_codec;
pub mod theme;
pub mod watcher;
pub mod worker;

pub use error::{ErrorCode, NspError, NspResult};
pub use ropey::Rope;
