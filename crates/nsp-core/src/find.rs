//! Find and replace inside one document.
//!
//! Works line by line on the rope, so nothing is copied and a pattern can't run away
//! across the whole file.

use crate::buffer::line_len;
use regex::Regex;
use ropey::Rope;
use std::borrow::Cow;
use std::ops::Range;

fn in_line<'a>(
    rope: &'a Rope,
    re: &'a Regex,
    line: usize,
) -> impl Iterator<Item = (Range<usize>, Cow<'a, str>, Range<usize>)> + 'a {
    let start = rope.line_to_char(line);
    let text: Cow<'a, str> = rope.line(line).slice(..line_len(rope, line)).into();
    let found: Vec<_> = re
        .find_iter(&text)
        .filter(|m| !m.is_empty())
        .map(|m| m.range())
        .collect();
    let (mut byte, mut chars) = (0, start);
    found.into_iter().map(move |m| {
        chars += text[byte..m.start].chars().count();
        let from = chars;
        chars += text[m.clone()].chars().count();
        byte = m.end;
        (from..chars, text.clone(), m)
    })
}

/// Every match, up to `limit`. Stops early when `stop` returns true.
pub fn find_all(
    rope: &Rope,
    re: &Regex,
    limit: usize,
    stop: impl Fn() -> bool,
) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for line in 0..rope.len_lines() {
        if out.len() >= limit || (line % 1024 == 0 && stop()) {
            break;
        }
        out.extend(in_line(rope, re, line).map(|m| m.0));
    }
    out.truncate(limit);
    out
}

/// The first match at or after `from`, wrapping around at the end.
pub fn next(rope: &Rope, re: &Regex, from: usize) -> Option<Range<usize>> {
    let first = rope.char_to_line(from);
    let lines = rope.len_lines();
    (first..lines)
        .flat_map(|l| in_line(rope, re, l))
        .map(|m| m.0)
        .find(|m| m.start >= from)
        .or_else(|| {
            (0..=first)
                .flat_map(|l| in_line(rope, re, l))
                .map(|m| m.0)
                .next()
        })
}

/// The last match that ends at or before `from`, wrapping around at the start.
pub fn previous(rope: &Rope, re: &Regex, from: usize) -> Option<Range<usize>> {
    let first = rope.char_to_line(from);
    let last_in = |l: usize, ok: &dyn Fn(&Range<usize>) -> bool| {
        in_line(rope, re, l).map(|m| m.0).filter(|m| ok(m)).last()
    };
    (0..=first)
        .rev()
        .find_map(|l| last_in(l, &|m| m.end <= from))
        .or_else(|| {
            (first..rope.len_lines())
                .rev()
                .find_map(|l| last_in(l, &|_| true))
        })
}

/// The edits that replace matches inside `within`. In regex mode `$1` and `${name}` refer
/// to groups; otherwise the replacement is used exactly as typed.
pub fn replacements(
    rope: &Rope,
    re: &Regex,
    with: &str,
    expand: bool,
    within: Range<usize>,
) -> Vec<(Range<usize>, String)> {
    let first = rope.char_to_line(within.start);
    let last = rope.char_to_line(within.end);
    let mut out = Vec::new();
    for line in first..=last {
        for (chars, text, bytes) in in_line(rope, re, line) {
            if chars.start < within.start || chars.end > within.end {
                continue;
            }
            let mut new = String::new();
            // Matched again in place, so look around and anchors see the whole line.
            match re.captures_at(&text, bytes.start) {
                Some(c) if expand => c.expand(with, &mut new),
                _ => new.push_str(with),
            }
            out.push((chars, new));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Options, matcher};

    fn re(q: &str, regex: bool) -> Regex {
        matcher(
            q,
            Options {
                regex,
                ..Options::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn finds_forwards_backwards_and_around() {
        let r = Rope::from_str("নোট a\nb নোট\n\na");
        let a = re("a", false);
        assert_eq!(find_all(&r, &a, 99, || false), [4..5, 13..14]);
        assert_eq!(next(&r, &a, 0), Some(4..5));
        assert_eq!(next(&r, &a, 5), Some(13..14));
        assert_eq!(next(&r, &a, 14), Some(4..5));
        assert_eq!(previous(&r, &a, 14), Some(13..14));
        assert_eq!(previous(&r, &a, 13), Some(4..5));
        assert_eq!(previous(&r, &a, 4), Some(13..14));
        assert_eq!(next(&r, &re("zz", false), 0), None);
        assert!(find_all(&r, &re("x*", true), 99, || false).is_empty());
    }

    #[test]
    fn replaces() {
        let r = Rope::from_str("john smith\njane doe\n");
        let all = 0..r.len_chars();
        let swap = replacements(&r, &re(r"(\w+) (\w+)", true), "$2, $1", true, all.clone());
        assert_eq!(
            swap,
            [(0..10, "smith, john".into()), (11..19, "doe, jane".into())]
        );
        let literal = replacements(&r, &re("doe", false), "$1", false, all);
        assert_eq!(literal, [(16..19, "$1".into())]);
        let part = replacements(&r, &re("j", false), "J", false, 5..19);
        assert_eq!(part.len(), 1);
    }
}
