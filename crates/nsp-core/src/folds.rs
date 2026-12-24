//! Which parts of a document can be folded away.

use crate::buffer::Fence;
use ropey::{Rope, RopeSlice};

/// `start` stays visible; the lines after it up to and including `end` are hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    pub start: usize,
    pub end: usize,
}

/// Past this, looking for folds isn't worth the memory traffic.
const MAX_LINES: usize = 500_000;

/// Every foldable range, sorted by its first line.
pub fn compute(rope: &Rope, markdown: bool) -> Vec<Fold> {
    if rope.len_lines() > MAX_LINES {
        return Vec::new();
    }
    let mut folds = if markdown {
        by_structure(rope)
    } else {
        by_indentation(rope)
    };
    folds.sort_by_key(|f| (f.start, std::cmp::Reverse(f.end)));
    folds.dedup_by_key(|f| f.start);
    folds
}

fn blank(line: RopeSlice<'_>) -> bool {
    line.chars().all(char::is_whitespace)
}

/// Markdown: sections under a heading, and fenced code.
fn by_structure(rope: &Rope) -> Vec<Fold> {
    let mut out = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut fence = Fence::default();
    let mut fence_start = 0;
    // Last line with text, so the blank lines before the next heading stay visible.
    let mut last_text = 0;
    let close = |open: &mut Vec<(usize, usize)>, level: usize, end: usize, out: &mut Vec<Fold>| {
        while let Some(&(l, start)) = open.last() {
            if l < level {
                break;
            }
            open.pop();
            if end > start {
                out.push(Fold { start, end });
            }
        }
    };
    for (i, line) in rope.lines().enumerate() {
        let was_open = fence.is_open();
        if fence.feed(line) {
            if was_open {
                out.push(Fold {
                    start: fence_start,
                    end: i,
                });
            } else {
                fence_start = i;
            }
        } else if !was_open && let Some(level) = heading_level(line) {
            close(&mut open, level, last_text, &mut out);
            open.push((level, i));
        }
        if !blank(line) {
            last_text = i;
        }
    }
    close(&mut open, 0, last_text, &mut out);
    out
}

fn heading_level(line: RopeSlice<'_>) -> Option<usize> {
    let mut chars = line.chars().skip_while(|&c| c == ' ').peekable();
    let mut n = 0;
    while chars.next_if_eq(&'#').is_some() {
        n += 1;
    }
    let ends = chars.peek().is_none_or(|c| c.is_whitespace());
    ((1..=6).contains(&n) && ends).then_some(n)
}

/// Code: a line folds the deeper indented lines that follow it.
fn by_indentation(rope: &Rope) -> Vec<Fold> {
    let mut out = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut last_text = 0;
    for (i, line) in rope.lines().enumerate() {
        if blank(line) {
            continue;
        }
        let mut indent = 0;
        for c in line.chars() {
            match c {
                ' ' => indent += 1,
                '\t' => indent += 4,
                _ => break,
            }
        }
        while let Some(&(depth, start)) = open.last() {
            if depth < indent {
                break;
            }
            open.pop();
            if last_text > start {
                out.push(Fold {
                    start,
                    end: last_text,
                });
            }
        }
        open.push((indent, i));
        last_text = i;
    }
    for (_, start) in open {
        if last_text > start {
            out.push(Fold {
                start,
                end: last_text,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folds(text: &str, markdown: bool) -> Vec<(usize, usize)> {
        compute(&Rope::from_str(text), markdown)
            .into_iter()
            .map(|f| (f.start, f.end))
            .collect()
    }

    #[test]
    fn markdown_sections_and_code() {
        let text = "# A\ntext\n\n## B\n```sh\n# not a heading\n```\n\n# C\nend\n";
        assert_eq!(folds(text, true), [(0, 6), (3, 6), (4, 6), (8, 9)]);
        assert_eq!(folds("#hashtag\ntext\n", true), []);
        assert_eq!(folds("# Only\n", true), []);
    }

    #[test]
    fn code_by_indentation() {
        let text = "fn a() {\n    if x {\n        y\n    }\n}\n\nfn b() {\n    z\n}\n";
        assert_eq!(folds(text, false), [(0, 3), (1, 2), (6, 7)]);
    }
}
