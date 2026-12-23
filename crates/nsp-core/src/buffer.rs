//! The text model behind the editor: a rope with several cursors and unlimited undo.
//!
//! All positions are character indices. A rope makes an edit in the middle of a 100 MB
//! file as cheap as one in a small note, and cloning it for a background worker is free.

use ropey::{Rope, RopeSlice};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::ops::Range;
use std::time::{Duration, Instant};
use unicode_segmentation::GraphemeCursor;

/// Typing pauses longer than this start a new undo step.
const TYPING_GROUP: Duration = Duration::from_millis(700);
/// Oldest undo steps are dropped once history holds this much text.
const MAX_HISTORY_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    /// Where the selection started.
    pub anchor: usize,
    /// Where the caret is.
    pub head: usize,
}

impl Selection {
    pub const fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }
    pub const fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }
    pub fn start(self) -> usize {
        self.anchor.min(self.head)
    }
    pub fn end(self) -> usize {
        self.anchor.max(self.head)
    }
    pub fn range(self) -> Range<usize> {
        self.start()..self.end()
    }
    pub fn is_caret(self) -> bool {
        self.anchor == self.head
    }
}

/// One replaced piece of text. `at` is valid at the moment the edit is applied.
#[derive(Debug, Clone)]
struct Edit {
    at: usize,
    removed: String,
    inserted: String,
}

/// Which lines an edit touched, so caches can be patched instead of rebuilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineDelta {
    pub first: usize,
    /// Lines that existed before, counted from `first`.
    pub old: usize,
    /// Lines there now, counted from `first`.
    pub new: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Typing,
    Erasing,
    Other,
}

#[derive(Debug)]
struct Step {
    edits: Vec<Edit>,
    before: Vec<Selection>,
    after: Vec<Selection>,
    state_before: u64,
    state_after: u64,
    kind: Kind,
    at: Instant,
}

impl Step {
    fn bytes(&self) -> usize {
        self.edits
            .iter()
            .map(|e| e.removed.len() + e.inserted.len() + size_of::<Edit>())
            .sum()
    }
}

#[derive(Debug)]
pub struct Buffer {
    rope: Rope,
    /// Sorted and disjoint. Never empty.
    selections: Vec<Selection>,
    /// Index of the selection the view follows.
    primary: usize,
    undo: Vec<Step>,
    redo: Vec<Step>,
    history_bytes: usize,
    /// Identifies the current content. Undoing back to a saved state restores its id,
    /// which is how the buffer knows it is clean again.
    state: u64,
    next_state: u64,
    saved_state: u64,
    /// Increases with every change to the text, including undo.
    revision: u64,
    deltas: Vec<LineDelta>,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new("")
    }
}

pub fn is_word_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        // Combining marks count: in Bangla or Hindi they are part of the word.
        !c.is_whitespace()
            && !matches!(c, '\u{a1}'..='\u{bf}' | '\u{2010}'..='\u{205e}' | '\u{3000}'..='\u{303f}' | '\u{964}' | '\u{965}')
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Punctuation,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if is_word_char(c) {
        Class::Word
    } else {
        Class::Punctuation
    }
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        Self::from_rope(Rope::from_str(text))
    }

    pub fn from_rope(rope: Rope) -> Self {
        Self {
            rope,
            selections: vec![Selection::default()],
            primary: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            history_bytes: 0,
            state: 0,
            next_state: 1,
            saved_state: 0,
            revision: 0,
            deltas: Vec::new(),
        }
    }

    // ---- reading ----

    pub fn rope(&self) -> &Rope {
        &self.rope
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }
    pub fn line_of(&self, pos: usize) -> usize {
        self.rope.char_to_line(pos.min(self.len_chars()))
    }
    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line.min(self.len_lines()))
    }
    /// End of the line, before its line break.
    pub fn line_end(&self, line: usize) -> usize {
        self.line_start(line) + self.line_len(line)
    }
    /// Characters in a line, without its line break.
    pub fn line_len(&self, line: usize) -> usize {
        line_len(&self.rope, line)
    }
    pub fn line(&self, line: usize) -> RopeSlice<'_> {
        let start = self.line_start(line);
        self.rope.slice(start..start + self.line_len(line))
    }
    pub fn text(&self, range: Range<usize>) -> String {
        self.rope.slice(range).into()
    }
    /// Line and column of a position, both starting at 0.
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let line = self.line_of(pos);
        (line, pos - self.line_start(line))
    }
    /// The position for a line and column, clamped to what exists.
    pub fn position(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.len_lines() - 1);
        self.line_start(line) + col.min(self.line_len(line))
    }

    // ---- selections ----

    pub fn selections(&self) -> &[Selection] {
        &self.selections
    }
    pub fn primary(&self) -> Selection {
        self.selections[self.primary]
    }

    /// Replaces the selections. The last one given becomes the primary.
    pub fn select(&mut self, selections: impl IntoIterator<Item = Selection>) {
        let len = self.len_chars();
        let mut all: Vec<_> = selections
            .into_iter()
            .map(|s| Selection::new(s.anchor.min(len), s.head.min(len)))
            .collect();
        let Some(&primary) = all.last() else { return };
        all.sort_by_key(|s| (s.start(), s.end()));
        let mut merged: Vec<Selection> = Vec::with_capacity(all.len());
        for s in all {
            match merged.last_mut() {
                // Touching is a merge only when one of them is a bare caret; two
                // adjacent selections are both kept.
                Some(m)
                    if s.start() < m.end()
                        || (s.start() == m.end() && (s.is_caret() || m.is_caret())) =>
                {
                    let end = m.end().max(s.end());
                    *m = if m.head < m.anchor || (m.is_caret() && s.head < s.anchor) {
                        Selection::new(end, m.start())
                    } else {
                        Selection::new(m.start(), end)
                    };
                }
                _ => merged.push(s),
            }
        }
        self.primary = merged
            .iter()
            .position(|m| m.start() <= primary.head && primary.head <= m.end())
            .unwrap_or(merged.len() - 1);
        self.selections = merged;
    }

    pub fn select_one(&mut self, s: Selection) {
        self.select([s]);
    }

    pub fn select_all(&mut self) {
        self.select_one(Selection::new(0, self.len_chars()));
    }

    pub fn collapse(&mut self) {
        let p = self.primary();
        self.select_one(if self.selections.len() > 1 {
            p
        } else {
            Selection::caret(p.head)
        });
    }

    pub fn add_selection(&mut self, s: Selection) {
        let mut all = self.selections.clone();
        all.push(s);
        self.select(all);
    }

    /// Moves every caret with `f`, which receives the buffer and a position.
    pub fn move_carets(&mut self, extend: bool, f: impl Fn(&Self, Selection) -> usize) {
        let p = self.primary;
        let mut moved: Vec<_> = self
            .selections
            .iter()
            .map(|&s| {
                let head = f(self, s);
                Selection::new(if extend { s.anchor } else { head }, head)
            })
            .collect();
        // `select` treats the last one as primary.
        let primary = moved.remove(p);
        moved.push(primary);
        self.select(moved);
    }

    pub fn move_left(&mut self, extend: bool) {
        self.move_carets(extend, |b, s| {
            if extend || s.is_caret() {
                b.prev_grapheme(s.head)
            } else {
                s.start()
            }
        });
    }
    pub fn move_right(&mut self, extend: bool) {
        self.move_carets(extend, |b, s| {
            if extend || s.is_caret() {
                b.next_grapheme(s.head)
            } else {
                s.end()
            }
        });
    }
    pub fn move_word_left(&mut self, extend: bool) {
        self.move_carets(extend, |b, s| b.prev_word(s.head));
    }
    pub fn move_word_right(&mut self, extend: bool) {
        self.move_carets(extend, |b, s| b.next_word(s.head));
    }

    /// First press goes to the first character that isn't a space, second to column 0.
    pub fn smart_home(&self, pos: usize) -> usize {
        let (line, col) = self.line_col(pos);
        let indent = self.indent_len(line);
        self.line_start(line) + if col == indent { 0 } else { indent }
    }

    fn indent_len(&self, line: usize) -> usize {
        self.line(line)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .count()
    }

    // ---- boundaries ----

    /// A window of text around `pos` that is small even inside a huge line.
    fn window(&self, pos: usize) -> (usize, Cow<'_, str>) {
        let from = pos.saturating_sub(64);
        let to = (pos + 64).min(self.len_chars());
        (from, Cow::from(self.rope.slice(from..to)))
    }

    /// The next position that doesn't split a user perceived character.
    pub fn next_grapheme(&self, pos: usize) -> usize {
        if pos >= self.len_chars() {
            return self.len_chars();
        }
        let (from, text) = self.window(pos);
        let byte = byte_of(&text, pos - from);
        GraphemeCursor::new(byte, text.len(), true)
            .next_boundary(&text, 0)
            .ok()
            .flatten()
            .map_or(pos + 1, |b| from + text[..b].chars().count())
    }

    pub fn prev_grapheme(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let (from, text) = self.window(pos);
        let byte = byte_of(&text, pos - from);
        GraphemeCursor::new(byte, text.len(), true)
            .prev_boundary(&text, 0)
            .ok()
            .flatten()
            .map_or(pos - 1, |b| from + text[..b].chars().count())
    }

    pub fn next_word(&self, pos: usize) -> usize {
        let mut chars = self.rope.chars_at(pos).peekable();
        let mut at = pos;
        let mut take = |want: &dyn Fn(char) -> bool| {
            while chars.next_if(|&c| want(c)).is_some() {
                at += 1;
            }
        };
        take(&|c| class(c) == Class::Space);
        if let Some(c) = self.rope.get_char(at) {
            let k = class(c);
            let mut rest = self.rope.chars_at(at);
            while rest.next().is_some_and(|c| class(c) == k) {
                at += 1;
            }
        }
        at
    }

    pub fn prev_word(&self, pos: usize) -> usize {
        let mut chars = self.rope.chars_at(pos);
        let mut at = pos;
        let mut kind = Class::Space;
        while let Some(c) = chars.prev() {
            let k = class(c);
            if kind == Class::Space {
                kind = k;
            } else if k != kind {
                break;
            }
            at -= 1;
        }
        at
    }

    /// The word, or run of similar characters, under a position.
    pub fn word_at(&self, pos: usize) -> Range<usize> {
        let (line, col) = self.line_col(pos);
        let (lo, hi) = (self.line_start(line), self.line_end(line));
        if lo == hi {
            return lo..hi;
        }
        // At the end of a word the word before is meant, not the space after it.
        let here = (pos < hi).then(|| class(self.rope.char(pos)));
        let before = (col > 0).then(|| class(self.rope.char(pos - 1)));
        let k = match (here, before) {
            (Some(Class::Word), _) | (_, None) => here,
            (_, Some(Class::Word)) | (None, _) => before,
            _ => here,
        }
        .unwrap_or(Class::Space);
        let start = pos
            - self
                .rope
                .chars_at(pos)
                .reversed()
                .take(pos - lo)
                .take_while(|&c| class(c) == k)
                .count();
        let end = pos
            + self
                .rope
                .chars_at(pos)
                .take(hi - pos)
                .take_while(|&c| class(c) == k)
                .count();
        start..end
    }

    // ---- editing ----

    pub fn is_dirty(&self) -> bool {
        self.state != self.saved_state
    }

    /// Records that a given state is what's on disk. The state is passed in because a
    /// save finishes later, and typing may have continued in the meantime.
    pub fn mark_saved(&mut self, state: u64) {
        self.saved_state = state;
    }

    /// Identifies the current content; see [`Self::mark_saved`].
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Forces the dirty flag on, for text restored after a crash.
    pub fn mark_unsaved(&mut self) {
        self.saved_state = u64::MAX;
    }

    /// Line changes since the last call.
    pub fn take_deltas(&mut self) -> Vec<LineDelta> {
        std::mem::take(&mut self.deltas)
    }

    fn splice(&mut self, at: usize, remove_chars: usize, insert: &str) {
        let first = self.rope.char_to_line(at);
        let last = self.rope.char_to_line(at + remove_chars);
        self.rope.remove(at..at + remove_chars);
        self.rope.insert(at, insert);
        let new = insert.bytes().filter(|&b| b == b'\n').count();
        self.deltas.push(LineDelta {
            first,
            old: last - first + 1,
            new: new + 1,
        });
        self.revision += 1;
    }

    /// Applies edits given in ascending order without overlap, as one undo step.
    fn edit(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        selections: Option<Vec<Selection>>,
        kind: Kind,
    ) {
        debug_assert!(edits.windows(2).all(|w| w[0].0.end <= w[1].0.start));
        if edits.iter().all(|(r, s)| r.is_empty() && s.is_empty()) {
            return;
        }
        let before = self.selections.clone();
        let after = selections.unwrap_or_else(|| {
            before
                .iter()
                .map(|s| {
                    let start = map_position(s.start(), &edits, s.is_caret());
                    let end = map_position(s.end(), &edits, true);
                    if s.head < s.anchor {
                        Selection::new(end, start)
                    } else {
                        Selection::new(start, end)
                    }
                })
                .collect()
        });
        // From the last to the first, so earlier positions stay valid.
        let applied: Vec<Edit> = edits
            .into_iter()
            .rev()
            .map(|(r, inserted)| {
                let removed = self.text(r.clone());
                self.splice(r.start, r.len(), &inserted);
                Edit {
                    at: r.start,
                    removed,
                    inserted,
                }
            })
            .collect();
        self.select_keeping_primary(after);
        self.record(applied, before, kind);
    }

    fn select_keeping_primary(&mut self, mut all: Vec<Selection>) {
        if self.primary < all.len() {
            let p = all.remove(self.primary);
            all.push(p);
        }
        self.select(all);
    }

    fn record(&mut self, mut edits: Vec<Edit>, before: Vec<Selection>, kind: Kind) {
        self.history_bytes -= self.redo.drain(..).map(|s| s.bytes()).sum::<usize>();
        let now = Instant::now();
        let state = self.next_state;
        self.next_state += 1;
        let joins = kind != Kind::Other
            && self.undo.last().is_some_and(|s| {
                s.kind == kind
                    && s.after == before
                    && s.state_after != self.saved_state
                    && now.duration_since(s.at) < TYPING_GROUP
            });
        if joins && let Some(step) = self.undo.last_mut() {
            let old = step.bytes();
            if let ([last], [new]) = (step.edits.as_mut_slice(), edits.as_slice())
                && kind == Kind::Typing
                && new.removed.is_empty()
                && new.at == last.at + last.inserted.chars().count()
            {
                last.inserted.push_str(&new.inserted);
            } else {
                step.edits.append(&mut edits);
            }
            step.after.clone_from(&self.selections);
            step.state_after = state;
            step.at = now;
            self.history_bytes += step.bytes() - old;
        } else {
            let step = Step {
                edits,
                before,
                after: self.selections.clone(),
                state_before: self.state,
                state_after: state,
                kind,
                at: now,
            };
            self.history_bytes += step.bytes();
            self.undo.push(step);
            while self.history_bytes > MAX_HISTORY_BYTES && self.undo.len() > 1 {
                self.history_bytes -= self.undo.remove(0).bytes();
            }
        }
        self.state = state;
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        for e in step.edits.iter().rev() {
            self.splice(e.at, e.inserted.chars().count(), &e.removed);
        }
        self.primary = 0;
        self.select(step.before.iter().copied());
        self.state = step.state_before;
        self.redo.push(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut step) = self.redo.pop() else {
            return false;
        };
        for e in &step.edits {
            self.splice(e.at, e.removed.chars().count(), &e.inserted);
        }
        self.primary = 0;
        self.select(step.after.iter().copied());
        self.state = step.state_after;
        // Typing after a redo must not extend the redone step.
        step.kind = Kind::Other;
        self.undo.push(step);
        true
    }

    /// Replaces everything, keeping the caret near where it was. For a file reloaded
    /// from disk; it can be undone.
    pub fn replace_all(&mut self, text: &str) {
        let (line, col) = self.line_col(self.primary().head);
        self.edit(
            vec![(0..self.len_chars(), text.to_owned())],
            Some(vec![Selection::default()]),
            Kind::Other,
        );
        let at = self.position(line, col);
        self.select_one(Selection::caret(at));
        if let Some(s) = self.undo.last_mut() {
            s.after.clone_from(&self.selections);
        }
    }

    /// Types text at every caret, replacing what is selected.
    pub fn insert(&mut self, text: &str) {
        let edits = self
            .selections
            .iter()
            .map(|s| (s.range(), text.to_owned()))
            .collect::<Vec<_>>();
        let carets = carets_after(&edits);
        let typing = !text.contains('\n') && self.selections.iter().all(|s| s.is_caret());
        let kind = if typing { Kind::Typing } else { Kind::Other };
        self.edit(edits, Some(carets), kind);
    }

    /// Inserts clipboard text. When it has one line per caret, each caret gets its own.
    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .collect();
        if self.selections.len() > 1 && lines.len() == self.selections.len() {
            let edits = self
                .selections
                .iter()
                .zip(lines)
                .map(|(s, l)| (s.range(), l.to_owned()))
                .collect::<Vec<_>>();
            let carets = carets_after(&edits);
            self.edit(edits, Some(carets), Kind::Other);
        } else {
            let edits = self
                .selections
                .iter()
                .map(|s| (s.range(), text.clone()))
                .collect::<Vec<_>>();
            let carets = carets_after(&edits);
            self.edit(edits, Some(carets), Kind::Other);
        }
    }

    /// The selected text. With nothing selected, the whole line, like most editors.
    pub fn copy(&self) -> String {
        if self.selections.iter().all(|s| s.is_caret()) {
            self.selected_lines()
                .into_iter()
                .map(|l| self.text(self.line_start(l.start)..self.line_end(l.end)) + "\n")
                .collect()
        } else {
            self.selections
                .iter()
                .filter(|s| !s.is_caret())
                .map(|s| self.text(s.range()))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    pub fn cut(&mut self) -> String {
        let text = self.copy();
        if self.selections.iter().all(|s| s.is_caret()) {
            self.delete_lines();
        } else {
            self.delete_with(Kind::Other, |_, s| s.range());
        }
        text
    }

    /// Deletes selections, or the range `f` returns for a bare caret.
    fn delete_with(&mut self, kind: Kind, f: impl Fn(&Self, Selection) -> Range<usize>) {
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for &s in &self.selections {
            let r = if s.is_caret() { f(self, s) } else { s.range() };
            match edits.last_mut() {
                Some((last, _)) if r.start < last.end => last.end = last.end.max(r.end),
                _ => edits.push((r, String::new())),
            }
        }
        let carets = carets_after(&edits);
        self.edit(edits, Some(carets), kind);
    }

    pub fn backspace(&mut self) {
        let unit = self.indent_unit().chars().count();
        self.delete_with(Kind::Erasing, |b, s| {
            let (line, col) = b.line_col(s.head);
            let spaces = b.indent_len(line) >= col
                && col >= unit
                && col.is_multiple_of(unit)
                && b.line(line)
                    .chars()
                    .skip(col - unit)
                    .take(unit)
                    .all(|c| c == ' ');
            if spaces {
                s.head - unit..s.head
            } else {
                b.prev_backspace(s.head)..s.head
            }
        });
    }

    /// Backspace removes one code point from a cluster built with combining marks, so a
    /// wrong vowel sign can be fixed without retyping the letter. Emoji and CRLF go whole.
    fn prev_backspace(&self, pos: usize) -> usize {
        let start = self.prev_grapheme(pos);
        let cluster = self.rope.slice(start..pos);
        let is_mark_cluster = cluster.len_chars() > 1
            && cluster
                .chars()
                .all(|c| matches!(c, '\u{300}'..='\u{36f}' | '\u{590}'..='\u{109f}'));
        if is_mark_cluster { pos - 1 } else { start }
    }

    pub fn delete_forward(&mut self) {
        self.delete_with(Kind::Erasing, |b, s| s.head..b.next_grapheme(s.head));
    }
    pub fn delete_word_left(&mut self) {
        self.delete_with(Kind::Other, |b, s| b.prev_word(s.head)..s.head);
    }
    pub fn delete_word_right(&mut self) {
        self.delete_with(Kind::Other, |b, s| s.head..b.next_word(s.head));
    }
    pub fn delete_to_line_start(&mut self) {
        self.delete_with(Kind::Other, |b, s| {
            let start = b.line_start(b.line_of(s.head));
            let from = if start == s.head {
                b.prev_grapheme(s.head)
            } else {
                start
            };
            from..s.head
        });
    }
    pub fn delete_to_line_end(&mut self) {
        self.delete_with(Kind::Other, |b, s| {
            let end = b.line_end(b.line_of(s.head));
            s.head..if end == s.head {
                b.next_grapheme(s.head)
            } else {
                end
            }
        });
    }

    // ---- whole lines ----

    /// Lines covered by each selection, inclusive, merged where they touch or overlap.
    fn selected_lines(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for s in &self.selections {
            let first = self.line_of(s.start());
            let mut last = self.line_of(s.end());
            // A selection that ends at column 0 doesn't include that line.
            if last > first && self.line_start(last) == s.end() {
                last -= 1;
            }
            match out.last_mut() {
                Some(r) if first <= r.end => r.end = r.end.max(last),
                _ => out.push(first..last),
            }
        }
        out
    }

    pub fn delete_lines(&mut self) {
        let edits: Vec<_> = self
            .selected_lines()
            .into_iter()
            .map(|l| {
                let end = self.line_start(l.end + 1).min(self.len_chars());
                let mut start = self.line_start(l.start);
                // The last line has no line break of its own; take the one before it.
                if self.line_end(l.end) == end && start > 0 {
                    start -= 1;
                }
                (start..end, String::new())
            })
            .fold(Vec::new(), |mut v: Vec<(Range<usize>, String)>, e| {
                match v.last_mut() {
                    Some(p) if e.0.start < p.0.end => p.0.end = e.0.end,
                    _ => v.push(e),
                }
                v
            });
        let carets = carets_after(&edits);
        self.edit(edits, Some(carets), Kind::Other);
    }

    pub fn move_lines(&mut self, down: bool) {
        let groups = self.selected_lines();
        let last_line = self.len_lines() - 1;
        let blocked = if down {
            groups.last().is_some_and(|g| g.end >= last_line)
        } else {
            groups.first().is_some_and(|g| g.start == 0)
        };
        if blocked {
            return;
        }
        let mut edits = Vec::new();
        let mut shifts = Vec::new();
        for g in &groups {
            let block = self.line_start(g.start)..self.line_end(g.end);
            let other = if down { g.end + 1 } else { g.start - 1 };
            let other_range = self.line_start(other)..self.line_end(other);
            let shift = other_range.len() + 1;
            let (whole, text) = if down {
                (
                    block.start..other_range.end,
                    format!("{}\n{}", self.text(other_range), self.text(block)),
                )
            } else {
                (
                    other_range.start..block.end,
                    format!("{}\n{}", self.text(block), self.text(other_range)),
                )
            };
            // Two groups with a single line between them would edit that line twice.
            if edits
                .last()
                .is_some_and(|(r, _): &(Range<usize>, String)| r.end > whole.start)
            {
                return;
            }
            edits.push((whole, text));
            shifts.push(shift);
        }
        let selections = self
            .selections
            .iter()
            .map(|s| {
                let line = self.line_of(s.start());
                let i = groups
                    .iter()
                    .position(|g| g.contains(&line) || g.end == line);
                let n = shifts[i.unwrap_or(0)];
                let go = |p: usize| if down { p + n } else { p - n };
                Selection::new(go(s.anchor), go(s.head))
            })
            .collect();
        self.edit(edits, Some(selections), Kind::Other);
    }

    pub fn duplicate_lines(&mut self, down: bool) {
        let groups = self.selected_lines();
        let edits: Vec<_> = groups
            .iter()
            .map(|g| {
                let block = self.text(self.line_start(g.start)..self.line_end(g.end));
                let at = self.line_end(g.end);
                (at..at, format!("\n{block}"))
            })
            .collect();
        let selections = self
            .selections
            .iter()
            .map(|s| {
                let line = self.line_of(s.start());
                // Text inserted above this selection, plus its own copy when moving down.
                let n: usize = groups
                    .iter()
                    .zip(&edits)
                    .filter(|(g, _)| g.end < line || (down && g.start <= line))
                    .map(|(_, e)| e.1.chars().count())
                    .sum();
                Selection::new(s.anchor + n, s.head + n)
            })
            .collect();
        self.edit(edits, Some(selections), Kind::Other);
    }

    /// Opens an empty line below, wherever the caret is in the current one.
    pub fn insert_line_below(&mut self) {
        let edits: Vec<_> = self
            .selected_lines()
            .into_iter()
            .map(|g| {
                let at = self.line_end(g.end);
                let indent: String = self
                    .line(g.end)
                    .chars()
                    .take(self.indent_len(g.end))
                    .collect();
                (at..at, format!("\n{indent}"))
            })
            .collect();
        let carets = carets_after(&edits);
        self.edit(edits, Some(carets), Kind::Other);
    }

    /// The indentation this document already uses.
    pub fn indent_unit(&self) -> String {
        let mut narrowest = usize::MAX;
        for line in self.rope.lines().take(400) {
            let mut chars = line.chars();
            match chars.next() {
                Some('\t') => return "\t".into(),
                Some(' ') => {
                    let n = 1 + chars.by_ref().take_while(|&c| c == ' ').count();
                    let blank = line.chars().all(char::is_whitespace);
                    if n >= 2 && !blank {
                        narrowest = narrowest.min(n);
                    }
                }
                _ => {}
            }
        }
        " ".repeat(match narrowest {
            4..=7 => 4,
            8 => 8,
            _ => 2,
        })
    }

    /// Tab: indents selected lines, or moves the caret to the next stop.
    pub fn tab(&mut self) {
        let unit = self.indent_unit();
        let in_text = self.selections.iter().all(|s| {
            let (line, col) = self.line_col(s.head);
            s.is_caret() && col > self.indent_len(line) && !self.caret_at_empty_item(line, col)
        });
        if !in_text {
            return self.indent_lines();
        }
        let edits: Vec<_> = self
            .selections
            .iter()
            .map(|s| {
                let col = self.line_col(s.head).1;
                let text = if unit == "\t" {
                    unit.clone()
                } else {
                    " ".repeat(unit.len() - col % unit.len())
                };
                (s.range(), text)
            })
            .collect();
        let carets = carets_after(&edits);
        self.edit(edits, Some(carets), Kind::Typing);
    }

    /// True right after a list marker with no text yet, where Tab should nest the item.
    fn caret_at_empty_item(&self, line: usize, col: usize) -> bool {
        let text = Cow::from(self.line(line));
        col == self.line_len(line)
            && ListItem::parse(&text).is_some_and(|i| text[i.content..].trim().is_empty())
    }

    pub fn indent_lines(&mut self) {
        let unit = self.indent_unit();
        let edits: Vec<_> = self
            .selected_lines()
            .into_iter()
            .flat_map(|g| g.start..=g.end)
            .filter(|&l| self.line_len(l) > 0 || self.selections.iter().all(|s| s.is_caret()))
            .map(|l| {
                let at = self.line_start(l);
                (at..at, unit.clone())
            })
            .collect();
        self.edit(edits, None, Kind::Other);
    }

    pub fn outdent_lines(&mut self) {
        let width = self.indent_unit().replace('\t', "    ").len();
        let edits: Vec<_> = self
            .selected_lines()
            .into_iter()
            .flat_map(|g| g.start..=g.end)
            .filter_map(|l| {
                let at = self.line_start(l);
                let n = match self.line(l).get_char(0)? {
                    '\t' => 1,
                    _ => self
                        .line(l)
                        .chars()
                        .take(width)
                        .take_while(|&c| c == ' ')
                        .count(),
                };
                (n > 0).then(|| (at..at + n, String::new()))
            })
            .collect();
        self.edit(edits, None, Kind::Other);
    }

    /// Adds or removes a line comment marker on the selected lines.
    pub fn toggle_comment(&mut self, open: &str, close: &str) {
        let lines: Vec<usize> = self
            .selected_lines()
            .into_iter()
            .flat_map(|g| g.start..=g.end)
            .filter(|&l| self.indent_len(l) < self.line_len(l))
            .collect();
        let commented = lines.iter().all(|&l| {
            let text = Cow::from(self.line(l));
            let t = text.trim();
            t.starts_with(open) && t.ends_with(close)
        });
        let column = lines.iter().map(|&l| self.indent_len(l)).min().unwrap_or(0);
        let mut edits = Vec::new();
        for l in lines {
            let start = self.line_start(l);
            let text = Cow::from(self.line(l));
            if commented {
                let from = start + self.indent_len(l);
                let body = &text.trim_start()[open.len()..];
                let extra = usize::from(body.starts_with(' ') && body.len() > close.len() + 1);
                edits.push((from..from + open.chars().count() + extra, String::new()));
                if !close.is_empty() {
                    let end = start + text.trim_end().chars().count();
                    let mut n = close.chars().count();
                    if text.trim_end()[..text.trim_end().len() - close.len()].ends_with(' ') {
                        n += 1;
                    }
                    let from = (end - n).max(edits.last().map_or(0, |e| e.0.end));
                    edits.push((from..end, String::new()));
                }
            } else {
                let at = start + column;
                edits.push((at..at, format!("{open} ")));
                if !close.is_empty() {
                    let end = self.line_end(l);
                    edits.push((end..end, format!(" {close}")));
                }
            }
        }
        self.edit(edits, None, Kind::Other);
    }

    /// Enter: keeps the indentation, continues Markdown lists and quotes, and opens up
    /// a pair of brackets.
    pub fn newline(&mut self, markdown: bool) {
        let unit = self.indent_unit();
        let mut edits = Vec::new();
        let mut back = Vec::new();
        for &s in &self.selections {
            let (line, col) = self.line_col(s.start());
            let before: String = self.line(line).chars().take(col).collect();
            let full = Cow::from(self.line(line));
            let mut tail = 0;
            let item = (markdown && s.is_caret())
                .then(|| ListItem::parse(&full))
                .flatten()
                .filter(|i| before.len() >= i.content && !self.inside_fence(line));
            let edit = if let Some(item) = item {
                if full[item.content..].trim().is_empty() {
                    // Enter on an empty item ends the list.
                    (self.line_start(line)..self.line_end(line), String::new())
                } else {
                    (s.range(), format!("\n{}", item.next_prefix(&full)))
                }
            } else {
                let indent: String = before
                    .chars()
                    .take_while(|c| matches!(c, ' ' | '\t'))
                    .collect();
                let opener = before.trim_end().chars().last();
                let next = self.rope.get_char(s.end());
                let closer = match opener {
                    Some('{') => Some('}'),
                    Some('[') => Some(']'),
                    Some('(') => Some(')'),
                    _ => None,
                };
                if markdown || !(closer.is_some() || opener == Some(':')) {
                    (s.range(), format!("\n{indent}"))
                } else if closer.is_some() && next == closer {
                    tail = 1 + indent.chars().count();
                    (s.range(), format!("\n{indent}{unit}\n{indent}"))
                } else {
                    (s.range(), format!("\n{indent}{unit}"))
                }
            };
            // Several carets in one empty item would delete the same line twice.
            if edits
                .last()
                .is_none_or(|(r, _): &(Range<usize>, String)| r.end <= edit.0.start)
            {
                edits.push(edit);
                back.push(tail);
            }
        }
        let carets = carets_after(&edits)
            .into_iter()
            .zip(back)
            .map(|(c, n)| Selection::caret(c.head - n))
            .collect();
        self.edit(edits, Some(carets), Kind::Other);
    }

    fn inside_fence(&self, line: usize) -> bool {
        let mut fence = Fence::default();
        for l in self.rope.lines().take(line) {
            fence.feed(l);
        }
        fence.is_open()
    }

    // ---- several carets ----

    /// Adds a caret on the line above the first or below the last one.
    pub fn add_caret_vertically(&mut self, down: bool) {
        let edge = if down {
            self.selections[self.selections.len() - 1]
        } else {
            self.selections[0]
        };
        let (line, col) = self.line_col(edge.head);
        let target = if down {
            (line + 1 < self.len_lines()).then_some(line + 1)
        } else {
            line.checked_sub(1)
        };
        if let Some(l) = target {
            self.add_selection(Selection::caret(self.position(l, col)));
        }
    }

    /// Selects the word under the caret, then each next place where it occurs.
    pub fn select_next_occurrence(&mut self) {
        let p = self.primary();
        if p.is_caret() {
            let w = self.word_at(p.head);
            return self.select_one(Selection::new(w.start, w.end));
        }
        let needle = self.text(p.range());
        let taken = |r: &Range<usize>| self.selections.iter().any(|s| s.start() == r.start);
        let found = occurrences(&self.rope, &needle, p.end(), self.len_chars())
            .chain(occurrences(&self.rope, &needle, 0, p.end()))
            .find(|r| !taken(r));
        if let Some(r) = found {
            self.add_selection(Selection::new(r.start, r.end));
        }
    }

    pub fn select_all_occurrences(&mut self) {
        let p = self.primary();
        let r = if p.is_caret() {
            self.word_at(p.head)
        } else {
            p.range()
        };
        if r.is_empty() {
            return;
        }
        let needle = self.text(r);
        let all: Vec<_> = occurrences(&self.rope, &needle, 0, self.len_chars())
            .take(10_000)
            .map(|r| Selection::new(r.start, r.end))
            .collect();
        self.select(all);
    }

    /// Replaces given ranges, ascending and disjoint, as one undo step.
    pub fn replace_ranges(&mut self, edits: Vec<(Range<usize>, String)>) {
        self.edit(edits, None, Kind::Other);
    }

    /// Moves a selection to `to`, or copies it there.
    pub fn drag_selection(&mut self, to: usize, copy: bool) {
        let s = self.primary();
        if s.is_caret() || (s.start() <= to && to <= s.end()) {
            return;
        }
        let text = self.text(s.range());
        let len = s.end() - s.start();
        let mut edits = vec![(to..to, text)];
        if !copy {
            edits.push((s.range(), String::new()));
            edits.sort_by_key(|e| e.0.start);
        }
        let start = if !copy && to > s.end() { to - len } else { to };
        self.edit(
            edits,
            Some(vec![Selection::new(start, start + len)]),
            Kind::Other,
        );
    }

    /// The bracket beside the caret and its partner.
    pub fn matching_bracket(&self) -> Option<(usize, usize)> {
        const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
        const LIMIT: usize = 20_000;
        let p = self.primary();
        if !p.is_caret() {
            return None;
        }
        [p.head.checked_sub(1), Some(p.head)]
            .into_iter()
            .flatten()
            .find_map(|at| {
                let c = self.rope.get_char(at)?;
                let &(open, close) = PAIRS.iter().find(|(a, b)| c == *a || c == *b)?;
                let mut depth = 0i32;
                let mut step = |c: char| {
                    depth += i32::from(c == open) - i32::from(c == close);
                    depth == 0
                };
                let offset = if c == open {
                    self.rope.chars_at(at).take(LIMIT).position(&mut step)
                } else {
                    let mut back = self.rope.chars_at(at + 1).reversed().take(LIMIT);
                    return back.position(&mut step).map(|n| (at - n, at));
                };
                offset.map(|n| (at, at + n))
            })
    }
}

pub(crate) fn line_len(rope: &Rope, line: usize) -> usize {
    if line >= rope.len_lines() {
        return 0;
    }
    let l = rope.line(line);
    let n = l.len_chars();
    n - usize::from(n > 0 && l.char(n - 1) == '\n')
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| i)
}

/// Where a position ends up after `edits`. `after` puts it behind text inserted there.
fn map_position(p: usize, edits: &[(Range<usize>, String)], after: bool) -> usize {
    let (mut added, mut removed) = (0, 0);
    for (r, text) in edits {
        match p.cmp(&r.start) {
            Ordering::Less => break,
            Ordering::Equal if !after => break,
            _ => {}
        }
        let n = text.chars().count();
        if p < r.end {
            return r.start + added - removed + n;
        }
        added += n;
        removed += r.len();
    }
    p + added - removed
}

fn carets_after(edits: &[(Range<usize>, String)]) -> Vec<Selection> {
    let (mut added, mut removed) = (0, 0);
    edits
        .iter()
        .map(|(r, text)| {
            added += text.chars().count();
            removed += r.len();
            Selection::caret(r.end + added - removed)
        })
        .collect()
}

/// Every place `needle` occurs, found line by line without copying the document.
fn occurrences<'a>(
    rope: &'a Rope,
    needle: &'a str,
    from: usize,
    to: usize,
) -> Box<dyn Iterator<Item = Range<usize>> + 'a> {
    let len = needle.chars().count();
    if len == 0 {
        return Box::new(std::iter::empty());
    }
    if needle.contains('\n') {
        let text = rope.slice(from..to).to_string();
        let found: Vec<_> = text
            .match_indices(needle)
            .map(|(b, _)| text[..b].chars().count() + from)
            .map(|c| c..c + len)
            .collect();
        return Box::new(found.into_iter());
    }
    let first = rope.char_to_line(from);
    let mut start = rope.line_to_char(first);
    Box::new(
        rope.lines_at(first)
            .take_while(move |l| {
                let here = start;
                start += l.len_chars();
                here < to
            })
            .scan(rope.line_to_char(first), move |at, line| {
                let base = *at;
                *at += line.len_chars();
                let text = Cow::from(line);
                Some(
                    text.match_indices(needle)
                        .map(|(b, _)| base + text[..b].chars().count())
                        .map(|c| c..c + len)
                        .collect::<Vec<_>>(),
                )
            })
            .flatten()
            .filter(move |r| r.start >= from && r.end <= to),
    )
}

/// A Markdown list item or quote at the start of a line.
struct ListItem {
    /// Bytes before the marker: indentation and quote signs.
    lead: usize,
    marker: Marker,
    /// Where the item's text starts, in bytes.
    content: usize,
    task: bool,
}

enum Marker {
    Bullet(char),
    Number(u64, char),
    Quote,
}

impl ListItem {
    fn parse(line: &str) -> Option<Self> {
        let b = line.as_bytes();
        let blanks = |mut i: usize| {
            while matches!(b.get(i), Some(b' ' | b'\t')) {
                i += 1;
            }
            i
        };
        let mut lead = blanks(0);
        let mut quoted = false;
        while b.get(lead) == Some(&b'>') {
            quoted = true;
            lead = blanks(lead + 1);
        }
        let digits = b[lead..].iter().take_while(|c| c.is_ascii_digit()).count();
        let (marker, end) = match b.get(lead + digits) {
            Some(&c @ (b'-' | b'*' | b'+')) if digits == 0 => (Marker::Bullet(c as char), lead + 1),
            Some(&c @ (b'.' | b')')) if (1..=9).contains(&digits) => (
                Marker::Number(line[lead..lead + digits].parse().ok()?, c as char),
                lead + digits + 1,
            ),
            _ => (Marker::Quote, lead),
        };
        let mut content = blanks(end);
        let quote = || {
            quoted.then_some(Self {
                lead,
                marker: Marker::Quote,
                content: lead,
                task: false,
            })
        };
        if matches!(marker, Marker::Quote) || content == end {
            return quote();
        }
        // `* * *` and `- - -` are dividers.
        let rest = &line[lead..];
        if rest.len() >= 3
            && ["-", "*"].iter().any(|m| {
                rest.replace([' ', '\t'], "").len() >= 3
                    && rest
                        .replace([' ', '\t', m.chars().next().unwrap_or('-')], "")
                        .is_empty()
            })
        {
            return None;
        }
        let task = matches!(
            b[content..],
            [b'[', b' ' | b'x' | b'X', b']', b' ' | b'\t', ..]
        ) || b[content..] == *b"[ ]";
        if task {
            content = blanks(content + 3);
        }
        Some(Self {
            lead,
            marker,
            content,
            task,
        })
    }

    fn next_prefix(&self, line: &str) -> String {
        let task = if self.task { "[ ] " } else { "" };
        let lead = &line[..self.lead];
        match self.marker {
            Marker::Bullet(c) => format!("{lead}{c} {task}"),
            Marker::Number(n, c) => format!("{lead}{}{c} {task}", n.saturating_add(1)),
            Marker::Quote => lead.to_owned(),
        }
    }
}

/// Tracks fenced code blocks while walking a document line by line.
#[derive(Default)]
pub(crate) struct Fence {
    open: Option<(char, usize)>,
}

impl Fence {
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns true when the line is itself an opening or closing fence.
    pub(crate) fn feed(&mut self, line: RopeSlice<'_>) -> bool {
        let mut chars = line.chars().peekable();
        let mut indent = 0;
        while chars.next_if_eq(&' ').is_some() {
            indent += 1;
        }
        let Some(&c @ ('`' | '~')) = chars.peek() else {
            return false;
        };
        let mut n = 0;
        while chars.next_if_eq(&c).is_some() {
            n += 1;
        }
        if n < 3 || indent > 3 {
            return false;
        }
        match self.open {
            Some((oc, on)) => {
                let closes = c == oc && n >= on && chars.all(char::is_whitespace);
                if closes {
                    self.open = None;
                }
                closes
            }
            None => {
                let opens = c == '~' || !chars.any(|c| c == '`');
                if opens {
                    self.open = Some((c, n));
                }
                opens
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` marks a caret and `[` `]` a selection whose caret is at the end.
    fn b(marked: &str) -> Buffer {
        let mut text = String::new();
        let mut sels = Vec::new();
        let mut open = None;
        for c in marked.chars() {
            let at = text.chars().count();
            match c {
                '|' => sels.push(Selection::caret(at)),
                '«' => open = Some(at),
                '»' => sels.push(Selection::new(open.take().unwrap(), at)),
                c => text.push(c),
            }
        }
        let mut b = Buffer::new(&text);
        b.select(sels);
        b
    }

    fn show(b: &Buffer) -> String {
        let mut marks: Vec<(usize, char)> = Vec::new();
        for s in b.selections() {
            if s.is_caret() {
                marks.push((s.head, '|'));
            } else {
                marks.push((s.start(), '«'));
                marks.push((s.end(), '»'));
            }
        }
        let mut out: Vec<char> = b.rope().chars().collect();
        for (at, c) in marks.into_iter().rev() {
            out.insert(at, c);
        }
        out.into_iter().collect()
    }

    fn after(marked: &str, f: impl Fn(&mut Buffer)) -> String {
        let mut buf = b(marked);
        let original = buf.rope().to_string();
        f(&mut buf);
        let shown = show(&buf);
        let edited = buf.rope().to_string();
        // Every command must undo and redo exactly.
        while buf.undo() {}
        assert_eq!(buf.rope().to_string(), original, "undo of {marked:?}");
        assert!(!buf.is_dirty());
        while buf.redo() {}
        assert_eq!(buf.rope().to_string(), edited, "redo of {marked:?}");
        shown
    }

    #[test]
    fn typing_at_several_carets() {
        assert_eq!(after("a|b|c«de»f", |b| b.insert("XY")), "aXY|bXY|cXY|f");
        assert_eq!(after("«ab»c«de»", |b| b.insert("")), "|c|");
    }

    #[test]
    fn typing_groups_into_one_undo_step() {
        let mut x = b("|");
        for c in ["h", "i", "!"] {
            x.insert(c);
        }
        assert_eq!(x.rope(), "hi!");
        assert!(x.is_dirty());
        x.undo();
        assert_eq!(x.rope(), "");
        assert!(!x.undo() && !x.is_dirty());
        x.redo();
        assert_eq!(show(&x), "hi!|");
    }

    #[test]
    fn a_save_point_is_never_merged_away() {
        let mut x = b("|");
        x.insert("a");
        x.mark_saved(x.state());
        x.insert("b");
        assert!(x.is_dirty());
        x.undo();
        assert_eq!(x.rope(), "a");
        assert!(!x.is_dirty(), "undoing back to the saved text is clean");
        x.undo();
        assert!(x.is_dirty());
    }

    #[test]
    fn erasing() {
        assert_eq!(after("ab|c|", Buffer::backspace), "a||".replace("||", "|"));
        assert_eq!(after("👨‍👩‍👧|x", Buffer::backspace), "|x");
        assert_eq!(after("|e\u{301}x", Buffer::delete_forward), "|x");
        assert_eq!(
            after("কি|", Buffer::backspace),
            "ক|",
            "removes the vowel sign only"
        );
        assert_eq!(after("  x\n    |a", Buffer::backspace), "  x\n  |a");
        assert_eq!(after("foo bar_1|", Buffer::delete_word_left), "foo |");
        assert_eq!(after("foo| bar;", Buffer::delete_word_right), "foo|;");
        assert_eq!(after("a\nbc|d", Buffer::delete_to_line_start), "a\n|d");
    }

    #[test]
    fn moving() {
        let mv = |s: &str, f: &dyn Fn(&mut Buffer)| {
            let mut x = b(s);
            f(&mut x);
            show(&x)
        };
        assert_eq!(mv("a👨‍👩‍👧|b", &|b| b.move_left(false)), "a|👨‍👩‍👧b");
        assert_eq!(mv("«ab»c", &|b| b.move_left(false)), "|abc");
        assert_eq!(mv("«ab»c", &|b| b.move_right(false)), "ab|c");
        assert_eq!(mv("|foo  bar", &|b| b.move_word_right(false)), "foo|  bar");
        assert_eq!(mv("foo  |bar", &|b| b.move_word_left(false)), "|foo  bar");
        assert_eq!(mv("আমার| নাম", &|b| b.move_word_left(false)), "|আমার নাম");
        assert_eq!(mv("|ab|c", &|b| b.move_right(false)), "a|bc|");
        assert_eq!(
            mv("a|b|", &|b| b.move_right(false)),
            "ab|",
            "carets that meet merge"
        );
        assert_eq!(mv("a|bc", &|b| b.move_right(true)), "a«b»c");
        let x = b("  ab|");
        assert_eq!(
            (x.smart_home(4), x.smart_home(2), x.smart_home(0)),
            (2, 0, 2)
        );
    }

    #[test]
    fn words_under_the_caret() {
        let x = b("|foo bar-baz\n\nx");
        assert_eq!(x.word_at(1), 0..3);
        assert_eq!(x.word_at(3), 0..3, "end of a word");
        assert_eq!(x.word_at(7), 4..7);
        assert_eq!(x.word_at(12), 12..12, "empty line");
    }

    #[test]
    fn line_commands() {
        assert_eq!(after("a\nb|\nc", |b| b.move_lines(true)), "a\nc\nb|");
        assert_eq!(after("a\nb|\nc", |b| b.move_lines(false)), "b|\na\nc");
        assert_eq!(after("a\nb\nc|", |b| b.move_lines(true)), "a\nb\nc|");
        assert_eq!(
            after("a\n«b\nc\n»d", |b| b.move_lines(false)),
            "«b\nc\n»a\nd"
        );
        assert_eq!(after("a|\nb", |b| b.duplicate_lines(true)), "a\na|\nb");
        assert_eq!(after("a|\nb", |b| b.duplicate_lines(false)), "a|\na\nb");
        assert_eq!(after("a\nb|\nc", Buffer::delete_lines), "a\n|c");
        assert_eq!(after("a\nb|", Buffer::delete_lines), "a|");
        assert_eq!(after("only|", Buffer::delete_lines), "|");
        assert_eq!(after("  a|b\nc", Buffer::insert_line_below), "  ab\n  |\nc");
    }

    #[test]
    fn indenting() {
        assert_eq!(after("a|b", Buffer::tab), "a |b");
        assert_eq!(after("|ab", Buffer::tab), "  |ab");
        assert_eq!(after("«a\n\nb»", Buffer::tab), "«  a\n\n  b»");
        assert_eq!(after("    x\n«a\nb»", Buffer::tab), "    x\n«    a\n    b»");
        assert_eq!(after("\tx\n|a", Buffer::tab), "\tx\n\t|a");
        assert_eq!(after("- |", Buffer::tab), "  - |");
        assert_eq!(after("«  a\n b\nc»", Buffer::outdent_lines), "«a\nb\nc»");
    }

    #[test]
    fn commenting() {
        let rs = |b: &mut Buffer| b.toggle_comment("//", "");
        assert_eq!(after("«  a\n\n    b»", rs), "«  // a\n\n  //   b»");
        assert_eq!(after("«  // a\n  //b»", rs), "«  a\n  b»");
        let html = |b: &mut Buffer| b.toggle_comment("<!--", "-->");
        assert_eq!(after("|a", html), "<!-- |a -->");
        assert_eq!(after("<!-- |a -->", html), "|a");
        assert_eq!(after("<!---->|", html), "|");
    }

    #[test]
    fn enter_continues_markdown() {
        let md = |s: &str| after(s, |b| b.newline(true));
        assert_eq!(md("- a|"), "- a\n- |");
        assert_eq!(md("- a|b"), "- a\n- |b");
        assert_eq!(md("  9. x|"), "  9. x\n  10. |");
        assert_eq!(md("- [x] done|"), "- [x] done\n- [ ] |");
        assert_eq!(md("> quote|"), "> quote\n> |");
        assert_eq!(md("- a\n- |"), "- a\n|", "an empty item ends the list");
        assert_eq!(md("- [ ] |"), "|");
        assert_eq!(md("|- a"), "\n|- a", "before the marker nothing continues");
        assert_eq!(md("---|"), "---\n|");
        assert_eq!(md("- - -|"), "- - -\n|");
        assert_eq!(md("**bold**|"), "**bold**\n|");
        assert_eq!(md("```\n- a|"), "```\n- a\n|", "not inside code");
        assert_eq!(md("  text|"), "  text\n  |");
    }

    #[test]
    fn enter_in_code() {
        let code = |s: &str| after(s, |b| b.newline(false));
        assert_eq!(code("fn f() {|}"), "fn f() {\n  |\n}");
        assert_eq!(code("    if x:|"), "    if x:\n        |");
        assert_eq!(code("- a|"), "- a\n|");
    }

    #[test]
    fn clipboard() {
        assert_eq!(b("a\nb|c\nd").copy(), "bc\n");
        assert_eq!(b("«a»\n«b»").copy(), "a\nb");
        assert_eq!(after("a\nb|\nc", |b| assert_eq!(b.cut(), "b\n")), "a\n|c");
        assert_eq!(after("|\n|", |b| b.paste("x\r\ny")), "x|\ny|");
        assert_eq!(after("|\n|", |b| b.paste("z")), "z|\nz|");
    }

    #[test]
    fn occurrences_and_extra_carets() {
        let mut x = b("fo|o bar foo\nfoo");
        x.select_next_occurrence();
        assert_eq!(show(&x), "«foo» bar foo\nfoo");
        x.select_next_occurrence();
        assert_eq!(show(&x), "«foo» bar «foo»\nfoo");
        x.select_next_occurrence();
        x.select_next_occurrence();
        assert_eq!(show(&x), "«foo» bar «foo»\n«foo»");
        let mut y = b("fo|o bar foo\nfoo");
        y.select_all_occurrences();
        assert_eq!(show(&y), show(&x));
        let mut z = b("ab|c\nx\nabc");
        z.add_caret_vertically(true);
        z.add_caret_vertically(true);
        assert_eq!(show(&z), "ab|c\nx|\na|bc");
    }

    #[test]
    fn dragging_text() {
        assert_eq!(after("«ab»cd", |b| b.drag_selection(4, false)), "cd«ab»");
        assert_eq!(after("ab«cd»", |b| b.drag_selection(0, false)), "«cd»ab");
        assert_eq!(after("ab«cd»", |b| b.drag_selection(0, true)), "«cd»abcd");
        assert_eq!(after("a«bc»d", |b| b.drag_selection(2, false)), "a«bc»d");
    }

    #[test]
    fn brackets() {
        assert_eq!(b("|(a[b]c)").matching_bracket(), Some((0, 6)));
        assert_eq!(b("(a[b]c)|").matching_bracket(), Some((0, 6)));
        assert_eq!(b("(a[b|]c)").matching_bracket(), Some((2, 4)));
        assert_eq!(b("(a|").matching_bracket(), None);
    }

    #[test]
    fn deltas_rebuild_the_line_structure() {
        let mut x = b("a\nb|\nc\nd");
        let mut lines = x.len_lines();
        let mut check = |x: &mut Buffer| {
            for d in x.take_deltas() {
                lines = lines - d.old + d.new;
            }
            assert_eq!(lines, x.len_lines());
        };
        x.insert("1\n2\n3");
        check(&mut x);
        x.move_lines(false);
        check(&mut x);
        x.select_all();
        x.backspace();
        check(&mut x);
        while x.undo() {}
        check(&mut x);
    }

    /// Random edits against a plain string, checking undo all the way back.
    #[test]
    fn random_edits_match_a_simple_model() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut rnd = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        let start = "one\ntwo ক্ষ\n\n- three 👍🏽\n";
        let mut x = Buffer::new(start);
        let mut model: Vec<char> = start.chars().collect();
        for _ in 0..3000 {
            let len = model.len();
            let (p, q) = (rnd(len + 1), rnd(len + 1));
            let (p, q) = (p.min(q), p.max(q).min(p.min(q) + 6));
            x.select_one(Selection::new(p, q));
            match rnd(4) {
                0 => {
                    x.insert("é\n");
                    model.splice(p..q, "é\n".chars());
                }
                1 if p < q => {
                    x.delete_forward();
                    model.drain(p..q);
                }
                2 => {
                    x.undo();
                    x.redo();
                }
                _ => {
                    x.insert("z");
                    model.splice(p..q, ['z']);
                }
            }
            let undone = x.rope().to_string();
            assert!(undone.chars().eq(model.iter().copied()));
        }
        while x.undo() {}
        assert_eq!(x.rope(), start);
        assert!(!x.is_dirty());
    }
}
