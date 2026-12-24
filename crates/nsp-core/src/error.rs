//! One error type for the whole core. Every variant carries a sentence that is fit to
//! show to a person, plus a stable code for logs and tests.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    NotFound,
    AccessDenied,
    Binary,
    TooLarge,
    Encoding,
    Io,
    InvalidInput,
    /// The file on disk is not the one we loaded or last saved.
    Conflict,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "E_NOT_FOUND",
            Self::AccessDenied => "E_ACCESS_DENIED",
            Self::Binary => "E_BINARY",
            Self::TooLarge => "E_TOO_LARGE",
            Self::Encoding => "E_ENCODING",
            Self::Io => "E_IO",
            Self::InvalidInput => "E_INVALID_INPUT",
            Self::Conflict => "E_CONFLICT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NspError {
    pub code: ErrorCode,
    pub message: String,
    pub path: Option<PathBuf>,
}

pub type NspResult<T> = Result<T, NspError>;

impl NspError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            path: None,
        }
    }

    pub fn at(code: ErrorCode, message: impl Into<String>, path: &Path) -> Self {
        Self {
            path: Some(path.to_path_buf()),
            ..Self::new(code, message)
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    /// Maps an I/O failure to the code and sentence that describe it best.
    pub fn io(path: &Path, e: &io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound => Self::at(
                ErrorCode::NotFound,
                "The file or folder could not be found.",
                path,
            ),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::at(
                ErrorCode::AccessDenied,
                "You don't have permission to do that here.",
                path,
            ),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                Self::at(ErrorCode::Io, "The disk is full.", path)
            }
            _ => Self::at(ErrorCode::Io, e.to_string(), path),
        }
    }
}

impl fmt::Display for NspError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}", self.message, self.code.as_str())?;
        if let Some(p) = &self.path {
            write!(f, ", {}", p.display())?;
        }
        f.write_str(")")
    }
}

impl std::error::Error for NspError {}
