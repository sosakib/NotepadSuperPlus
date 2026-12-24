//! Text search across a folder. Walks in parallel, honours `.gitignore`, and uses the
//! `regex` crate, whose running time is linear in the input: no pattern a user types can
//! hang the app.

use crate::error::{ErrorCode, NspError, NspResult};
use crate::{files, text_codec};
use ignore::{WalkBuilder, WalkState};
use regex::{Regex, RegexBuilder};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const MAX_MATCHES: usize = 2000;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PREVIEW: usize = 200;
/// Characters kept before a match when a long line has to be cut.
const PREVIEW_LEAD: usize = 40;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

/// Builds the matcher shared by workspace search and the find bar.
pub fn matcher(query: &str, opts: Options) -> NspResult<Regex> {
    if query.is_empty() {
        return Err(NspError::invalid_input("Type something to search for."));
    }
    let base = if opts.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    let pattern = if opts.whole_word {
        format!(r"\b(?:{base})\b")
    } else {
        base
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!opts.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| {
            let reason = match &e {
                regex::Error::CompiledTooBig(_) => "it is too large".to_owned(),
                // The parser's message spans lines; the last one says what is wrong.
                other => other
                    .to_string()
                    .lines()
                    .last()
                    .unwrap_or_default()
                    .trim_start_matches("error: ")
                    .to_owned(),
            };
            NspError::invalid_input(format!("That pattern isn't valid: {reason}"))
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Line and column both start at 1; the column counts characters.
    pub line: usize,
    pub column: usize,
    /// Length in characters.
    pub len: usize,
    pub preview: String,
    /// The matched part of `preview`, in bytes.
    pub highlight: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMatches {
    pub path: PathBuf,
    pub matches: Vec<Match>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    pub files: Vec<FileMatches>,
    pub total: usize,
    pub files_searched: usize,
    /// There were more matches than the limit.
    pub truncated: bool,
}

/// More files than this are never listed, so a home folder opened by mistake stays harmless.
const MAX_FILES: usize = 50_000;

/// Every file under `root` that search would look at, sorted, for jumping to one by name.
pub fn files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<_> = WalkBuilder::new(root)
        .require_git(false)
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(ignore::DirEntry::into_path)
        .take(MAX_FILES)
        .collect();
    out.sort_unstable();
    out
}

/// Searches every text file under `root`. Returns `None` when `cancelled` was raised.
pub fn search(
    root: &Path,
    query: &str,
    opts: Options,
    cancelled: &AtomicBool,
) -> NspResult<Option<Results>> {
    let re = matcher(query, opts)?;
    let root = files::canonical(root)?;
    if !root.is_dir() {
        return Err(NspError::at(
            ErrorCode::InvalidInput,
            "That isn't a folder.",
            &root,
        ));
    }
    let found = Mutex::new(Vec::new());
    let total = AtomicUsize::new(0);
    let searched = AtomicUsize::new(0);

    WalkBuilder::new(&root)
        // Plenty of folders have a `.gitignore` and are not Git repositories.
        .require_git(false)
        .max_filesize(Some(MAX_FILE_BYTES))
        .build_parallel()
        .run(|| {
            Box::new(|entry| {
                if cancelled.load(Ordering::Relaxed) || total.load(Ordering::Relaxed) > MAX_MATCHES
                {
                    return WalkState::Quit;
                }
                let Ok(entry) = entry else {
                    return WalkState::Continue;
                };
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    return WalkState::Continue;
                }
                let Some(text) = read_text(entry.path()) else {
                    return WalkState::Continue;
                };
                searched.fetch_add(1, Ordering::Relaxed);
                let matches = search_text(&re, &text, MAX_MATCHES + 1);
                if !matches.is_empty() {
                    total.fetch_add(matches.len(), Ordering::Relaxed);
                    found
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(FileMatches {
                            path: entry.into_path(),
                            matches,
                        });
                }
                WalkState::Continue
            })
        });

    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut files = found.into_inner().unwrap_or_else(|e| e.into_inner());
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut left = MAX_MATCHES;
    let mut truncated = false;
    files.retain_mut(|f| {
        truncated |= f.matches.len() > left;
        f.matches.truncate(left);
        left -= f.matches.len();
        !f.matches.is_empty()
    });
    Ok(Some(Results {
        total: MAX_MATCHES - left,
        files,
        files_searched: searched.into_inner(),
        truncated,
    }))
}

/// Decoded the same way as when the file is opened, so UTF-16 and legacy files are found
/// too. Version 1 skipped both.
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if text_codec::looks_binary(&bytes) {
        return None;
    }
    Some(text_codec::decode(bytes).text)
}

fn search_text(re: &Regex, text: &str, limit: usize) -> Vec<Match> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        // Running totals, so a long line full of matches isn't recounted for each one.
        let (mut byte, mut chars) = (0, 0);
        for m in re.find_iter(line).filter(|m| !m.is_empty()) {
            chars += line[byte..m.start()].chars().count();
            byte = m.start();
            let (preview, highlight) = preview(line, m.range());
            out.push(Match {
                line: i + 1,
                column: chars + 1,
                len: m.as_str().chars().count(),
                preview,
                highlight,
            });
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

/// Cuts a line down to the part worth showing, always keeping the match in view.
fn preview(line: &str, m: Range<usize>) -> (String, Range<usize>) {
    let indent = line.len() - line.trim_start().len();
    let mut start = indent.min(m.start);
    if line[start..m.end].chars().nth(MAX_PREVIEW).is_some() {
        start = line[..m.start]
            .char_indices()
            .rev()
            .nth(PREVIEW_LEAD - 1)
            .map_or(start, |(i, _)| i);
    }
    let end = line[start..]
        .char_indices()
        .nth(MAX_PREVIEW)
        .map_or(line.trim_end().len().max(m.end), |(i, _)| start + i);
    let lead = if start > indent { "…" } else { "" };
    let text = format!("{lead}{}", &line[start..end]);
    let from = lead.len() + m.start - start;
    let to = (lead.len() + m.end - start).min(text.len());
    (text, from..to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{TempDir, tempdir};

    fn workspace() -> TempDir {
        let d = tempdir().unwrap();
        fs::write(
            d.path().join("a.md"),
            "Hello world\nsecond line\nhello again\n",
        )
        .unwrap();
        fs::write(d.path().join("b.md"), "nothing here\n").unwrap();
        d
    }

    fn run(d: &TempDir, q: &str, opts: Options) -> Results {
        search(d.path(), q, opts, &AtomicBool::new(false))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn finds_matches_with_positions() {
        let r = run(&workspace(), "hello", Options::default());
        assert_eq!((r.total, r.files_searched, r.truncated), (2, 2, false));
        let m = &r.files[0].matches;
        assert_eq!((m[0].line, m[0].column, m[0].len), (1, 1, 5));
        assert_eq!(m[1].line, 3);
        assert_eq!(&m[0].preview[m[0].highlight.clone()], "Hello");
    }

    #[test]
    fn toggles() {
        let d = workspace();
        let case = Options {
            case_sensitive: true,
            ..Options::default()
        };
        assert_eq!(run(&d, "Hello", case).total, 1);
        let word = Options {
            whole_word: true,
            ..Options::default()
        };
        assert_eq!(run(&d, "second", word).total, 1);
        assert_eq!(run(&d, "econd", word).total, 0);
        let regex = Options {
            regex: true,
            ..Options::default()
        };
        assert_eq!(run(&d, r"h\w+o", regex).total, 2);
        assert_eq!(
            run(&d, r"x*", regex).total,
            0,
            "empty matches are not results"
        );
        assert_eq!(run(&d, r"h\w+o", Options::default()).total, 0);
        let e = search(d.path(), "([", regex, &AtomicBool::new(false)).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn honours_gitignore_without_a_repository() {
        let d = workspace();
        fs::write(d.path().join(".gitignore"), "a.md\n").unwrap();
        assert_eq!(run(&d, "hello", Options::default()).total, 0);
    }

    #[test]
    fn reads_other_encodings() {
        let d = tempdir().unwrap();
        let bytes = text_codec::encode("say hello\r\n", text_codec::TextEncoding::Utf16Le).unwrap();
        fs::write(d.path().join("u16.txt"), bytes).unwrap();
        fs::write(d.path().join("w.txt"), b"caf\xE9 hello\n").unwrap();
        fs::write(d.path().join("bin"), b"\0hello").unwrap();
        assert_eq!(run(&d, "hello", Options::default()).total, 2);
    }

    #[test]
    fn stops_at_the_limit_and_when_cancelled() {
        let d = tempdir().unwrap();
        for f in ["a", "b"] {
            fs::write(d.path().join(f), "x\n".repeat(MAX_MATCHES)).unwrap();
        }
        let r = run(&d, "x", Options::default());
        assert_eq!((r.total, r.truncated), (MAX_MATCHES, true));
        let stop = AtomicBool::new(true);
        assert!(
            search(d.path(), "x", Options::default(), &stop)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn long_lines_keep_the_match_in_view() {
        let line = format!("{}নোট{}", "আ".repeat(500), "z".repeat(500));
        let m = &search_text(&matcher("নোট", Options::default()).unwrap(), &line, 9)[0];
        assert_eq!(m.column, 501);
        assert_eq!(&m.preview[m.highlight.clone()], "নোট");
        assert!(m.preview.chars().count() <= MAX_PREVIEW + 1);
        let short = &search_text(&matcher("b", Options::default()).unwrap(), "    a b  ", 9)[0];
        assert_eq!(short.preview, "a b");
    }

    #[test]
    fn lists_files_by_the_same_rules() {
        let d = tempdir().unwrap();
        for f in ["b.md", "a.md", "sub/c.txt", "skip/d.log", ".hidden"] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        std::fs::write(d.path().join(".gitignore"), "skip/\n").unwrap();
        let names: Vec<_> = files(d.path())
            .iter()
            .map(|p| p.strip_prefix(d.path()).unwrap().to_owned())
            .collect();
        assert_eq!(names, ["a.md", "b.md", "sub/c.txt"].map(PathBuf::from));
    }
}
