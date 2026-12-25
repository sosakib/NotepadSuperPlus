//! The source editor: a widget that lays out and paints only the lines on screen.
//!
//! The text lives in a [`Buffer`]. This file turns it into rows, keeps the scroll
//! position, and maps keys and pointer input to buffer operations. The scroll position is
//! a line plus an offset into it, never a pixel count from the top, so nothing jumps when
//! the height of a line further up turns out to differ from its estimate.

use crate::style::{self, color};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Event, EventFilter, FontFamily, FontId, Galley, Id, Key,
    Modifiers, Pos2, Rect, Response, Sense, Stroke, TextFormat, Ui, accesskit, pos2,
    text::{LayoutJob, LayoutSection, TextWrapping},
    vec2,
};
use nsp_core::buffer::{Buffer, LineDelta, Selection};
use nsp_core::folds::Fold;
use nsp_core::highlight::{LineSpans, Token};
use nsp_core::theme::Theme;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

/// Lines longer than this are cut into rows of equal length instead of being wrapped at
/// words. Laying out a megabyte of minified JSON as one paragraph would take seconds.
const LONG_LINE: usize = 10_000;
/// Rows between the caret and the edge when scrolling to it.
const MARGIN_ROWS: f32 = 1.0;
const SCROLLBAR: f32 = 12.0;
const HIDDEN: u32 = 1 << 31;
const CHUNK: usize = 512;
const BLINK: f64 = 0.53;
/// Highlighting other occurrences of the selection stops above this selection length.
const MAX_OCCURRENCE: usize = 200;

/// How the editor should look. Changing anything here lays the text out again.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub font: FontFamily,
    pub size: f32,
    pub wrap: bool,
    pub theme: &'static Theme,
    pub markdown: bool,
    pub editable: bool,
    /// Room above the first and below the last row. Text that scrolls by shows there too,
    /// under whatever covers it.
    pub pad: [f32; 2],
}

/// Find results to paint.
#[derive(Default, Clone, Copy)]
pub struct Marks<'a> {
    pub found: &'a [Range<usize>],
    pub current: Option<usize>,
}

pub struct Output {
    pub response: Response,
    /// The reader moved the view, as opposed to the caret or the app.
    pub scrolled: bool,
    /// Typing was refused because the document is read only.
    pub refused: bool,
}

/// Rows per line, with sums per chunk so that finding a position among millions of lines
/// stays cheap.
#[derive(Default)]
struct Heights {
    rows: Vec<u32>,
    lens: Vec<u32>,
    chunks: Vec<u64>,
    longest: u32,
    cols: usize,
    wrap: bool,
}

fn shown(rows: u32) -> u64 {
    if rows & HIDDEN == 0 {
        u64::from(rows)
    } else {
        0
    }
}

impl Heights {
    fn estimate(&self, len: u32) -> u32 {
        if self.wrap || len as usize > LONG_LINE {
            (len as usize).div_ceil(self.cols.max(1)).max(1) as u32
        } else {
            1
        }
    }

    fn rebuild(&mut self, buf: &Buffer) {
        self.lens = line_lens(buf, 0..buf.len_lines());
        self.reflow();
    }

    /// Estimates every line again after a change of width or font.
    fn reflow(&mut self) {
        let hidden: Vec<bool> = self.rows.iter().map(|r| r & HIDDEN != 0).collect();
        self.rows = self
            .lens
            .iter()
            .enumerate()
            .map(|(i, &l)| {
                self.estimate(l)
                    | if hidden.get(i) == Some(&true) {
                        HIDDEN
                    } else {
                        0
                    }
            })
            .collect();
        self.resum(0);
    }

    fn resum(&mut self, from: usize) {
        self.chunks.truncate(from / CHUNK);
        let done = self.chunks.len() * CHUNK;
        self.chunks.extend(
            self.rows[done..]
                .chunks(CHUNK)
                .map(|c| c.iter().copied().map(shown).sum::<u64>()),
        );
        self.longest = self.lens.iter().copied().max().unwrap_or(0);
    }

    fn splice(&mut self, buf: &Buffer, d: LineDelta) {
        let old = d.first..d.first + d.old;
        // Later edits in the same batch may have removed lines this one added; what is
        // missing here is measured when they are applied.
        let lens = line_lens(buf, d.first..(d.first + d.new).min(buf.len_lines()));
        let mut rows: Vec<u32> = lens.iter().map(|&l| self.estimate(l)).collect();
        rows.resize(d.new, 1);
        let mut lens = lens;
        lens.resize(d.new, 0);
        self.rows.splice(old.clone(), rows);
        self.lens.splice(old, lens);
    }

    fn set(&mut self, line: usize, rows: u32) {
        let slot = &mut self.rows[line];
        let new = rows | (*slot & HIDDEN);
        if *slot != new {
            self.chunks[line / CHUNK] = self.chunks[line / CHUNK] + shown(new) - shown(*slot);
            *slot = new;
        }
    }

    fn hidden(&self, line: usize) -> bool {
        self.rows.get(line).is_some_and(|r| r & HIDDEN != 0)
    }

    fn total(&self) -> u64 {
        self.chunks.iter().sum()
    }

    /// Rows above `line`.
    fn before(&self, line: usize) -> u64 {
        let c = line / CHUNK;
        self.chunks[..c].iter().sum::<u64>()
            + self.rows[c * CHUNK..line]
                .iter()
                .copied()
                .map(shown)
                .sum::<u64>()
    }

    /// The line that contains row `row` and the rows left inside it.
    fn at(&self, mut row: u64) -> (usize, u64) {
        let mut line = 0;
        for &c in &self.chunks {
            if row < c {
                break;
            }
            row -= c;
            line += CHUNK;
        }
        while line < self.rows.len() {
            let r = shown(self.rows[line]);
            if row < r {
                return (line, row);
            }
            row -= r;
            line += 1;
        }
        (self.rows.len().saturating_sub(1), 0)
    }
}

fn line_lens(buf: &Buffer, lines: Range<usize>) -> Vec<u32> {
    let mut starts = lines.start..=lines.end;
    let Some(mut prev) = starts.next().map(|l| buf.line_start(l)) else {
        return Vec::new();
    };
    if lines.len() < 1000 {
        return lines.map(|l| buf.line_len(l) as u32).collect();
    }
    // Walking the chunks once is far quicker than a lookup per line.
    let mut out = Vec::with_capacity(lines.len());
    let from = prev;
    let mut at = prev;
    for chunk in buf.rope().slice(from..).chunks() {
        for c in chunk.chars() {
            if c == '\n' {
                out.push((at - prev) as u32);
                prev = at + 1;
                if out.len() == lines.len() {
                    return out;
                }
            }
            at += 1;
        }
    }
    out.push((at - prev) as u32);
    out.truncate(lines.len());
    out
}

/// A position on screen: a line, a row inside it and a distance from the left.
#[derive(Clone, Copy, Debug)]
struct Spot {
    line: usize,
    row: usize,
    x: f32,
}

enum Drag {
    /// Selecting; the anchor is the range first clicked, so words and lines stay whole.
    Select {
        anchor: Range<usize>,
        unit: Unit,
        others: Vec<Selection>,
    },
    /// Alt and drag: a rectangle, one selection per row.
    Rectangle { from: Pos2, top: usize },
    /// The selected text was pressed. It moves if the pointer does.
    Text { from: Pos2, moving: bool },
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Char,
    Word,
    Line,
}

#[derive(Clone, Copy)]
enum Reveal {
    Nearest,
    Center,
}

#[derive(Default)]
struct Clicks {
    time: f64,
    pos: Pos2,
    count: u32,
}

/// The revision and caret a search for brackets was for, and the pair it found.
type BracketCache = (u64, usize, Option<(usize, usize)>);

pub struct EditorView {
    heights: Heights,
    spans: Vec<Option<LineSpans>>,
    /// First changed line per revision, for edits the highlighter has not answered yet.
    unanswered: Vec<(u64, usize)>,
    asked: Option<(u64, Range<usize>)>,
    folds: Arc<[Fold]>,
    folded: BTreeSet<usize>,
    jobs: HashMap<usize, LayoutJob>,
    look: Option<Look>,
    char_width: f32,
    row_height: f32,
    ppp: f32,
    top: usize,
    offset: f32,
    scroll_x: f32,
    view: Rect,
    reveal: Option<(Reveal, u8)>,
    goals: Vec<f32>,
    goals_for: Vec<Selection>,
    drag: Option<Drag>,
    clicks: Clicks,
    preedit: String,
    blink_from: f64,
    /// Set by Escape, so the Tab key can leave the editor once.
    tab_leaves: bool,
    brackets: Option<BracketCache>,
    visible: Range<usize>,
}

impl EditorView {
    pub fn new(buf: &mut Buffer) -> Self {
        buf.take_deltas();
        let mut heights = Heights {
            cols: 80,
            ..Heights::default()
        };
        heights.rebuild(buf);
        Self {
            spans: vec![None; buf.len_lines()],
            heights,
            unanswered: vec![(buf.revision(), 0)],
            asked: None,
            folds: Arc::new([]),
            folded: BTreeSet::new(),
            jobs: HashMap::new(),
            look: None,
            char_width: 8.0,
            row_height: 20.0,
            ppp: 1.0,
            top: 0,
            offset: 0.0,
            scroll_x: 0.0,
            view: Rect::ZERO,
            reveal: None,
            goals: Vec::new(),
            goals_for: Vec::new(),
            drag: None,
            clicks: Clicks::default(),
            preedit: String::new(),
            blink_from: 0.0,
            tab_leaves: false,
            brackets: None,
            visible: 0..0,
        }
    }

    // ---- What the app asks for ----

    /// Brings the caret into view on the next frame, unfolding whatever hides it.
    pub fn reveal_caret(&mut self, center: bool) {
        let how = if center {
            Reveal::Center
        } else {
            Reveal::Nearest
        };
        // Twice, because the first frame replaces estimated heights with real ones.
        self.reveal = Some((how, 2));
    }

    /// The source line at the top of the view, starting at 0, with a fraction.
    pub fn top_line(&self) -> f32 {
        let rows = self
            .heights
            .rows
            .get(self.top)
            .map_or(1, |r| shown(*r).max(1));
        self.top as f32 + (self.offset / (rows as f32 * self.row_height)).clamp(0.0, 1.0)
    }

    pub fn scroll_to_line(&mut self, line: f32) {
        let last = self.heights.rows.len().saturating_sub(1);
        let n = (line.max(0.0) as usize).min(last);
        self.top = n;
        while self.heights.hidden(self.top) && self.top > 0 {
            self.top -= 1;
        }
        let rows = shown(self.heights.rows[self.top]).max(1) as f32;
        self.offset = if self.top == n {
            line.fract().max(0.0) * rows * self.row_height
        } else {
            0.0
        };
    }

    /// The highlighter's question for what is on screen now, unless already asked.
    pub fn highlight_request(&mut self, buf: &Buffer) -> Option<(usize, Range<usize>)> {
        let revision = buf.revision();
        let v = self.visible.clone();
        let missing = self.spans[v.start.min(self.spans.len())..v.end.min(self.spans.len())]
            .iter()
            .any(Option::is_none);
        let new_text = self.asked.as_ref().is_none_or(|a| a.0 != revision);
        if !new_text && !(missing && self.asked.as_ref().is_some_and(|a| a.1 != v)) {
            return None;
        }
        self.asked = Some((revision, v.clone()));
        let from = self.unanswered.iter().map(|u| u.1).min();
        Some((from.unwrap_or(usize::MAX), v))
    }

    pub fn set_spans(&mut self, buf: &Buffer, revision: u64, first: usize, lines: Vec<LineSpans>) {
        self.unanswered.retain(|u| u.0 > revision);
        if revision != buf.revision() {
            return;
        }
        for (i, spans) in lines.into_iter().enumerate() {
            if let Some(slot) = self.spans.get_mut(first + i)
                && slot.as_ref() != Some(&spans)
            {
                *slot = Some(spans);
                self.jobs.remove(&(first + i));
            }
        }
    }

    pub fn set_folds(&mut self, buf: &Buffer, revision: u64, folds: Arc<[Fold]>) {
        if revision == buf.revision() {
            self.folds = folds;
            self.folded
                .retain(|l| self.folds.iter().any(|f| f.start == *l));
            self.apply_folds();
        }
    }

    /// Asks for the colours once more. The highlighter drops a question when another
    /// document's comes in, so this is needed when a document is shown again.
    pub fn ask_again(&mut self) {
        self.asked = None;
    }

    #[cfg(test)]
    pub fn is_coloured(&self) -> bool {
        self.spans.first().is_some_and(Option::is_some)
    }

    /// Forgets all colours, for when the file's type changed.
    pub fn forget_highlighting(&mut self, buf: &Buffer) {
        self.spans.fill(None);
        self.jobs.clear();
        self.asked = None;
        self.unanswered = vec![(buf.revision(), 0)];
    }

    pub fn fold_all(&mut self, buf: &mut Buffer) {
        self.folded = self.folds.iter().map(|f| f.start).collect();
        self.after_folding(buf);
    }

    pub fn unfold_all(&mut self) {
        self.folded.clear();
        self.apply_folds();
    }

    fn after_folding(&mut self, buf: &mut Buffer) {
        self.apply_folds();
        // A caret inside a fold would be invisible: put it at the end of the fold's line.
        let moved: Vec<Selection> = buf
            .selections()
            .iter()
            .map(|s| {
                let mut line = buf.line_of(s.head);
                if !self.heights.hidden(line) {
                    return *s;
                }
                while line > 0 && self.heights.hidden(line) {
                    line -= 1;
                }
                Selection::caret(buf.line_end(line))
            })
            .collect();
        if moved != buf.selections() {
            buf.select(moved);
        }
    }

    fn apply_folds(&mut self) {
        for r in &mut self.heights.rows {
            *r &= !HIDDEN;
        }
        for f in self.folds.iter().filter(|f| self.folded.contains(&f.start)) {
            let end = (f.end + 1).min(self.heights.rows.len());
            if f.start + 1 < end {
                for r in &mut self.heights.rows[f.start + 1..end] {
                    *r |= HIDDEN;
                }
            }
        }
        self.heights.resum(0);
        while self.top > 0 && self.heights.hidden(self.top) {
            self.top -= 1;
            self.offset = 0.0;
        }
    }

    fn unfold_around(&mut self, line: usize) {
        if self.heights.hidden(line) {
            let folds = Arc::clone(&self.folds);
            for f in folds.iter().filter(|f| f.start < line && line <= f.end) {
                self.folded.remove(&f.start);
            }
            self.apply_folds();
        }
    }

    // ---- Keeping up with the text ----

    fn sync(&mut self, buf: &mut Buffer) {
        let deltas = buf.take_deltas();
        if deltas.is_empty() {
            return;
        }
        let mut lowest = usize::MAX;
        for d in deltas {
            lowest = lowest.min(d.first);
            self.heights.splice(buf, d);
            let old = d.first..d.first + d.old;
            if d.old == d.new {
                // Keep the old colours until the new ones arrive; most edits change few.
                for l in old {
                    self.jobs.remove(&l);
                }
            } else {
                let keep = self.spans.get(d.first).cloned().flatten();
                self.spans
                    .splice(old.clone(), std::iter::repeat_n(None, d.new));
                if d.new > 0 {
                    self.spans[d.first] = keep;
                }
                let shift = |l: usize| l - d.old + d.new;
                self.jobs = std::mem::take(&mut self.jobs)
                    .into_iter()
                    .filter(|(l, _)| !old.contains(l))
                    .map(|(l, j)| (if l < d.first { l } else { shift(l) }, j))
                    .collect();
                self.folded = std::mem::take(&mut self.folded)
                    .into_iter()
                    .filter(|l| *l <= d.first || *l >= old.end)
                    .map(|l| if l >= old.end { shift(l) } else { l })
                    .collect();
                self.folds = self
                    .folds
                    .iter()
                    .filter(|f| f.start <= d.first || f.start >= old.end)
                    .map(|f| {
                        let mv = |l: usize| if l >= old.end { shift(l) } else { l };
                        Fold {
                            start: mv(f.start),
                            end: mv(f.end),
                        }
                    })
                    .filter(|f| f.end > f.start)
                    .collect();
                if self.top >= old.end {
                    self.top = shift(self.top);
                } else if self.top > d.first {
                    self.top = (d.first + d.new)
                        .saturating_sub(1)
                        .max(d.first)
                        .min(self.top);
                }
            }
        }
        debug_assert_eq!(self.heights.rows.len(), buf.len_lines());
        self.heights.resum(lowest);
        self.top = self.top.min(self.heights.rows.len() - 1);
        self.unanswered.push((buf.revision(), lowest));
    }

    fn restyle(&mut self, ui: &Ui, look: &Look, text_width: f32) {
        let font = FontId::new(look.size, look.font.clone());
        let ppp = ui.pixels_per_point();
        let char_width = ui.fonts_mut(|f| f.glyph_width(&font, '0')).max(1.0);
        let round = |v: f32| (v * ppp).round() / ppp;
        let row_height = round(look.size * 1.6);
        let cols = ((text_width / char_width) as usize).max(10);
        let reflow = cols != self.heights.cols || look.wrap != self.heights.wrap;
        if self.look.as_ref() != Some(look)
            || self.char_width != char_width
            || self.ppp != ppp
            || reflow
        {
            // Keep the same text at the top while its height changes.
            let top = self.top_line();
            self.jobs.clear();
            self.look = Some(look.clone());
            self.char_width = char_width;
            self.row_height = row_height;
            self.ppp = ppp;
            if reflow {
                self.heights.cols = cols;
                self.heights.wrap = look.wrap;
                self.heights.reflow();
                self.scroll_to_line(top);
            }
        }
    }

    // ---- Layout ----

    fn is_long(&self, line: usize) -> bool {
        self.heights.lens[line] as usize > LONG_LINE
    }

    fn format(&self, look: &Look, style: nsp_core::highlight::Style, bad: bool) -> TextFormat {
        let mut f = TextFormat {
            line_height: Some(self.row_height),
            valign: Align::Center,
            ..style::text_format(
                FontId::new(look.size, look.font.clone()),
                style::token_color(look.theme, style.token),
                style.bold || style.token == Token::Heading,
                style.italic,
            )
        };
        if style.token == Token::Link && look.markdown {
            f.underline = Stroke::new(1.0, f.color);
        }
        if bad {
            f.background = color(look.theme.danger).gamma_multiply(0.35);
        }
        f
    }

    /// Characters map to glyphs one to one, so columns can be read off the layout.
    fn build_job(&self, buf: &Buffer, line: usize, cols: Range<usize>, wrap: f32) -> LayoutJob {
        let Some(look) = &self.look else {
            return LayoutJob::default();
        };
        let spans = if self.is_long(line) {
            None
        } else {
            self.spans.get(line).and_then(Option::as_ref)
        };
        let mut job = LayoutJob {
            wrap: TextWrapping::wrap_at_width(wrap),
            break_on_newline: false,
            keep_trailing_whitespace: true,
            ..LayoutJob::default()
        };
        let mut spans = spans.map(|s| s.iter()).into_iter().flatten();
        let mut span_end = 0;
        let mut style = nsp_core::highlight::Style::default();
        let mut bytes = 0;
        let mut col = 0;
        let mut open: Option<(usize, TextFormat, f32, (nsp_core::highlight::Style, bool))> = None;
        let close = |job: &mut LayoutJob, open: &mut Option<_>| {
            if let Some((from, format, leading_space, _)) = open.take() {
                let mut s = LayoutSection::new(byte(from)..byte(job.text.len()), format);
                s.leading_space = leading_space;
                job.sections.push(s);
            }
        };
        for c in buf.line(line).chars_at(cols.start).take(cols.len()) {
            while bytes >= span_end {
                match spans.next() {
                    Some(s) => {
                        span_end += s.len as usize;
                        style = s.style;
                    }
                    None => {
                        span_end = usize::MAX;
                        style = nsp_core::highlight::Style::default();
                    }
                }
            }
            bytes += c.len_utf8();
            if c == '\t' {
                // Room before the glyph rather than after: then the end of a line that
                // ends in a tab is still where its last glyph ends.
                let width = 4 - col % 4;
                close(&mut job, &mut open);
                let from = job.text.len();
                job.text.push(' ');
                let lead = (width - 1) as f32 * self.char_width;
                open = Some((from, self.format(look, style, false), lead, (style, true)));
                close(&mut job, &mut open);
                col += width;
                continue;
            }
            let (c, bad) = visible_char(c);
            if open.as_ref().is_none_or(|o| o.3 != (style, bad)) {
                close(&mut job, &mut open);
                let from = job.text.len();
                open = Some((from, self.format(look, style, bad), 0.0, (style, bad)));
            }
            job.text.push(c);
            col += 1;
        }
        close(&mut job, &mut open);
        if job.sections.is_empty() {
            job.sections.push(LayoutSection::new(
                byte(0)..byte(0),
                self.format(look, nsp_core::highlight::Style::default(), false),
            ));
        }
        job
    }

    /// Lays a line out and records its real height.
    fn galley(&mut self, ui: &Ui, buf: &Buffer, line: usize) -> Arc<Galley> {
        let wrap = if self.look.as_ref().is_some_and(|l| l.wrap) {
            self.heights.cols as f32 * self.char_width + 0.5
        } else {
            f32::INFINITY
        };
        if !self.jobs.contains_key(&line) {
            let job = self.build_job(buf, line, 0..buf.line_len(line), wrap);
            self.jobs.insert(line, job);
        }
        // The toolkit caches the result and rebuilds it if its glyph atlas moves, which
        // is why the galley itself is not kept here.
        let galley = ui.fonts_mut(|f| f.layout_job(self.jobs[&line].clone()));
        self.heights.set(line, galley.rows.len().max(1) as u32);
        galley
    }

    fn long_row(&self, ui: &Ui, buf: &Buffer, line: usize, row: usize) -> Arc<Galley> {
        let cols = self.heights.cols;
        let len = buf.line_len(line);
        let job = self.build_job(
            buf,
            line,
            (row * cols).min(len)..((row + 1) * cols).min(len),
            f32::INFINITY,
        );
        ui.fonts_mut(|f| f.layout_job(job))
    }

    fn row_count(&mut self, ui: &Ui, buf: &Buffer, line: usize) -> usize {
        if self.heights.hidden(line) {
            0
        } else if self.is_long(line) {
            shown(self.heights.rows[line]) as usize
        } else {
            self.galley(ui, buf, line).rows.len().max(1)
        }
    }

    /// The columns a row covers.
    fn row_cols(&mut self, ui: &Ui, buf: &Buffer, line: usize, row: usize) -> Range<usize> {
        if self.is_long(line) {
            let len = buf.line_len(line);
            let c = self.heights.cols;
            return (row * c).min(len)..((row + 1) * c).min(len);
        }
        let g = self.galley(ui, buf, line);
        let start = g.rows.iter().take(row).map(|r| r.glyphs.len()).sum();
        start..start + g.rows.get(row).map_or(0, |r| r.glyphs.len())
    }

    /// Where a column is drawn, as a row and a distance from the left.
    fn place(&mut self, ui: &Ui, buf: &Buffer, line: usize, col: usize) -> (usize, f32) {
        if self.is_long(line) {
            let c = self.heights.cols;
            let last = (shown(self.heights.rows[line]) as usize).max(1) - 1;
            let row = (col / c).min(last);
            let g = self.long_row(ui, buf, line, row);
            return (row, glyph_edge(&g, 0, col - row * c));
        }
        let g = self.galley(ui, buf, line);
        let mut start = 0;
        for (i, r) in g.rows.iter().enumerate() {
            let n = r.glyphs.len();
            if col < start + n || i + 1 == g.rows.len() {
                return (i, glyph_edge(&g, i, col.saturating_sub(start)));
            }
            start += n;
        }
        (0, 0.0)
    }

    /// The column nearest to a point in a row.
    fn col_at(&mut self, ui: &Ui, buf: &Buffer, spot: Spot) -> usize {
        let cols = self.row_cols(ui, buf, spot.line, spot.row);
        let (g, row) = if self.is_long(spot.line) {
            (self.long_row(ui, buf, spot.line, spot.row), 0)
        } else {
            (self.galley(ui, buf, spot.line), spot.row)
        };
        let Some(r) = g.rows.get(row) else {
            return cols.start;
        };
        let mut left = 0.0_f32;
        let mut n = r.glyphs.len();
        for (i, glyph) in r.glyphs.iter().enumerate() {
            let right = left.max(glyph.max_x());
            if spot.x < (left + right) / 2.0 {
                n = i;
                break;
            }
            left = right;
        }
        let rows = self.row_count(ui, buf, spot.line);
        // The end of a wrapped row and the start of the next are the same position. Stay
        // on the row that was clicked.
        if n == cols.len() && n > 0 && spot.row + 1 < rows {
            n -= 1;
        }
        cols.start + n
    }

    fn position_at(&mut self, ui: &Ui, buf: &Buffer, spot: Spot) -> usize {
        let p = buf.line_start(spot.line) + self.col_at(ui, buf, spot);
        // Never stop in the middle of an emoji or a letter with its marks.
        let snapped = buf.next_grapheme(buf.prev_grapheme(p));
        if p == 0 || p == buf.line_start(spot.line) {
            p
        } else {
            snapped
        }
    }

    /// The row under a point, clamped to the text.
    fn spot_at(&mut self, ui: &Ui, buf: &Buffer, text: Rect, p: Pos2) -> Spot {
        let x = p.x - text.left() + self.scroll_x;
        let mut y = text.top() - self.offset;
        let mut line = self.top;
        if p.y < y {
            let up = ((y - p.y) / self.row_height).ceil() as isize;
            let (line, row) = self.step(ui, buf, line, 0, -up);
            return Spot { line, row, x };
        }
        let mut last = Spot { line, row: 0, x };
        while line < buf.len_lines() {
            let rows = self.row_count(ui, buf, line);
            if rows > 0 {
                let bottom = y + rows as f32 * self.row_height;
                let row = (((p.y - y) / self.row_height).max(0.0) as usize).min(rows - 1);
                last = Spot { line, row, x };
                if p.y < bottom {
                    return last;
                }
                y = bottom;
            }
            line += 1;
        }
        last
    }

    /// Moves by whole rows, over folded lines.
    fn step(
        &mut self,
        ui: &Ui,
        buf: &Buffer,
        mut line: usize,
        row: usize,
        mut by: isize,
    ) -> (usize, usize) {
        let mut row = row as isize;
        while by != 0 {
            let rows = self.row_count(ui, buf, line) as isize;
            let room = if by > 0 { rows - 1 - row } else { row };
            if by.abs() <= room {
                return (line, (row + by) as usize);
            }
            let next = if by > 0 {
                (line + 1..buf.len_lines()).find(|&l| !self.heights.hidden(l))
            } else {
                (0..line).rev().find(|&l| !self.heights.hidden(l))
            };
            let Some(next) = next else {
                return (line, if by > 0 { rows - 1 } else { 0 } as usize);
            };
            if by > 0 {
                by -= room + 1;
                row = 0;
            } else {
                by += room + 1;
                row = self.row_count(ui, buf, next) as isize - 1;
            }
            line = next;
        }
        (line, row.max(0) as usize)
    }

    // ---- Scrolling ----

    fn scroll_by(&mut self, ui: &Ui, buf: &Buffer, dy: f32) {
        if dy.abs() > self.view.height() * 4.0 {
            let y = self.heights.before(self.top) as f32 * self.row_height + self.offset + dy;
            self.scroll_to_y(y);
            return;
        }
        self.offset += dy;
        while self.offset < 0.0 {
            let Some(prev) = (0..self.top).rev().find(|&l| !self.heights.hidden(l)) else {
                self.offset = 0.0;
                break;
            };
            self.top = prev;
            self.offset += self.row_count(ui, buf, prev) as f32 * self.row_height;
        }
        loop {
            let h = self.row_count(ui, buf, self.top) as f32 * self.row_height;
            if self.offset < h {
                break;
            }
            let Some(next) = (self.top + 1..buf.len_lines()).find(|&l| !self.heights.hidden(l))
            else {
                break;
            };
            self.offset -= h;
            self.top = next;
        }
        self.clamp();
    }

    fn y(&self) -> f64 {
        self.heights.before(self.top) as f64 * f64::from(self.row_height) + f64::from(self.offset)
    }

    fn max_y(&self) -> f64 {
        let rows = self.heights.total() as f64 * f64::from(self.row_height);
        (rows + 8.0 - f64::from(self.view.height())).max(0.0)
    }

    fn clamp(&mut self) {
        let max = self.max_y();
        if self.y() > max {
            self.scroll_to_y(max as f32);
        }
    }

    fn scroll_to_y(&mut self, y: f32) {
        let y = f64::from(y).clamp(0.0, self.max_y());
        let row = (y / f64::from(self.row_height)) as u64;
        let (line, rest) = self.heights.at(row);
        self.top = line;
        self.offset = (y - self.heights.before(line) as f64 * f64::from(self.row_height)) as f32;
        self.offset = self.offset.clamp(0.0, (rest + 1) as f32 * self.row_height);
    }

    fn do_reveal(&mut self, ui: &Ui, buf: &Buffer, how: Reveal) {
        let head = buf.primary().head;
        let (line, col) = buf.line_col(head);
        self.unfold_around(line);
        let (row, x) = self.place(ui, buf, line, col);
        let rh = f64::from(self.row_height);
        let caret = (self.heights.before(line) + row as u64) as f64 * rh;
        let height = f64::from(self.view.height());
        let margin = f64::from(MARGIN_ROWS) * rh;
        let y = self.y();
        let target = if caret < y + margin.min(height / 4.0) {
            Some(match how {
                Reveal::Center => caret - height / 2.0,
                Reveal::Nearest => caret - margin,
            })
        } else if caret + rh > y + height - margin.min(height / 4.0) {
            Some(match how {
                Reveal::Center => caret - height / 2.0,
                Reveal::Nearest => caret + rh + margin - height,
            })
        } else {
            None
        };
        if let Some(t) = target {
            self.scroll_to_y(t as f32);
        }
        let w = self.view.width() - SCROLLBAR;
        let edge = self.char_width * 4.0;
        if self.look.as_ref().is_some_and(|l| l.wrap) {
            self.scroll_x = 0.0;
        } else if x < self.scroll_x + edge {
            self.scroll_x = (x - edge).max(0.0);
        } else if x > self.scroll_x + w - edge {
            self.scroll_x = x - w + edge;
        }
    }

    // ---- Keys ----

    /// Moves every caret by rows, remembering the column it set out from.
    fn vertical(&mut self, ui: &Ui, buf: &mut Buffer, rows: isize, extend: bool) {
        let sels = buf.selections().to_vec();
        if self.goals_for != sels || self.goals.len() != sels.len() {
            self.goals = sels
                .iter()
                .map(|s| {
                    let (l, c) = buf.line_col(s.head);
                    self.place(ui, buf, l, c).1
                })
                .collect();
        }
        let goals = self.goals.clone();
        let mut out = Vec::with_capacity(sels.len());
        for (s, &x) in sels.iter().zip(&goals) {
            let (l, c) = buf.line_col(s.head);
            let (row, _) = self.place(ui, buf, l, c);
            let (line, new_row) = self.step(ui, buf, l, row, rows);
            let head = if (line, new_row) == (l, row) {
                // Nowhere to go: the first row goes to the start, the last to the end.
                if rows < 0 {
                    buf.line_start(l)
                } else {
                    buf.line_end(l)
                }
            } else {
                self.position_at(
                    ui,
                    buf,
                    Spot {
                        line,
                        row: new_row,
                        x,
                    },
                )
            };
            out.push(Selection::new(if extend { s.anchor } else { head }, head));
        }
        let n = out.len();
        buf.select(out);
        self.goals_for = buf.selections().to_vec();
        if self.goals_for.len() == n {
            self.goals = goals;
        }
    }

    fn row_edges(&mut self, ui: &Ui, buf: &mut Buffer, end: bool, extend: bool) {
        let sels = buf.selections().to_vec();
        let moved: Vec<_> = sels
            .iter()
            .map(|s| {
                let (l, c) = buf.line_col(s.head);
                let (row, _) = self.place(ui, buf, l, c);
                let cols = self.row_cols(ui, buf, l, row);
                let start = buf.line_start(l);
                let last_row = cols.end == buf.line_len(l);
                let head = match (end, row) {
                    (true, _) if last_row => start + cols.end,
                    (true, _) => buf.prev_grapheme(start + cols.end),
                    // The first press stops at the text, the second at the margin.
                    (false, 0) => buf.smart_home(s.head),
                    (false, _) => start + cols.start,
                };
                Selection::new(if extend { s.anchor } else { head }, head)
            })
            .collect();
        buf.select(moved);
    }

    /// Handles a key. Returns whether it meant anything here.
    fn key(&mut self, ui: &Ui, buf: &mut Buffer, look: &Look, key: Key, m: Modifiers) -> Action {
        let mac = ui.ctx().os().is_mac();
        let word = if mac { m.alt } else { m.ctrl };
        let page = ((self.view.height() / self.row_height) as isize - 1).max(1);
        let sh = m.shift;
        let edit = look.editable;
        let cmd = m.command;
        match key {
            // Must come before the plain arrows.
            Key::ArrowUp | Key::ArrowDown if m.alt && !(word && !m.alt) => {
                let down = key == Key::ArrowDown;
                if cmd {
                    buf.add_caret_vertically(down);
                } else if !edit {
                    return Action::Refused;
                } else if sh {
                    buf.duplicate_lines(down);
                } else {
                    buf.move_lines(down);
                }
            }
            Key::ArrowLeft if cmd && mac => self.row_edges(ui, buf, false, sh),
            Key::ArrowRight if cmd && mac => self.row_edges(ui, buf, true, sh),
            Key::ArrowUp if cmd && mac => buf.move_carets(sh, |_, _| 0),
            Key::ArrowDown if cmd && mac => buf.move_carets(sh, |b, _| b.len_chars()),
            Key::ArrowLeft if word => buf.move_word_left(sh),
            Key::ArrowRight if word => buf.move_word_right(sh),
            Key::ArrowUp if cmd => {
                self.scroll_by(ui, buf, -self.row_height);
                return Action::Scrolled;
            }
            Key::ArrowDown if cmd => {
                self.scroll_by(ui, buf, self.row_height);
                return Action::Scrolled;
            }
            Key::ArrowLeft => buf.move_left(sh),
            Key::ArrowRight => buf.move_right(sh),
            Key::ArrowUp => self.vertical(ui, buf, -1, sh),
            Key::ArrowDown => self.vertical(ui, buf, 1, sh),
            Key::PageUp => {
                self.scroll_by(ui, buf, -(page as f32) * self.row_height);
                self.vertical(ui, buf, -page, sh);
            }
            Key::PageDown => {
                self.scroll_by(ui, buf, page as f32 * self.row_height);
                self.vertical(ui, buf, page, sh);
            }
            Key::Home if cmd => buf.move_carets(sh, |_, _| 0),
            Key::End if cmd => buf.move_carets(sh, |b, _| b.len_chars()),
            Key::Home => self.row_edges(ui, buf, false, sh),
            Key::End => self.row_edges(ui, buf, true, sh),
            Key::A if cmd => {
                buf.select_all();
                return Action::Quiet;
            }
            Key::D if cmd && !sh => buf.select_next_occurrence(),
            Key::L if cmd && sh => {
                buf.select_all_occurrences();
                return Action::Quiet;
            }
            Key::L if cmd => {
                let lines: Vec<_> = buf
                    .selections()
                    .iter()
                    .map(|s| {
                        let (a, b) = (buf.line_of(s.start()), buf.line_of(s.end()));
                        let end = if b + 1 < buf.len_lines() {
                            buf.line_start(b + 1)
                        } else {
                            buf.len_chars()
                        };
                        Selection::new(buf.line_start(a), end)
                    })
                    .collect();
                buf.select(lines);
            }
            Key::OpenBracket | Key::CloseBracket if cmd && sh => {
                let line = buf.line_of(buf.primary().head);
                self.fold_at(buf, line, key == Key::OpenBracket);
            }
            Key::Escape => {
                if buf.selections().len() > 1 || !buf.primary().is_caret() {
                    buf.collapse();
                } else {
                    self.tab_leaves = true;
                    return Action::Quiet;
                }
            }
            _ => return self.edit_key(buf, look, key, m, mac, word),
        }
        Action::Moved
    }

    fn edit_key(
        &mut self,
        buf: &mut Buffer,
        look: &Look,
        key: Key,
        m: Modifiers,
        mac: bool,
        word: bool,
    ) -> Action {
        let (cmd, sh) = (m.command, m.shift);
        let edit: fn(&mut Buffer, &Look) = match key {
            Key::Backspace if cmd && mac => |b, _| b.delete_to_line_start(),
            Key::Delete if cmd && mac => |b, _| b.delete_to_line_end(),
            Key::Backspace if word => |b, _| b.delete_word_left(),
            Key::Delete if word => |b, _| b.delete_word_right(),
            Key::Backspace => |b, _| b.backspace(),
            Key::Delete => |b, _| b.delete_forward(),
            Key::Enter if cmd => |b, _| b.insert_line_below(),
            Key::Enter => |b, l| b.newline(l.markdown),
            Key::Tab if sh => |b, _| b.outdent_lines(),
            Key::Tab if !cmd && !m.alt => |b, _| b.tab(),
            Key::OpenBracket if cmd => |b, _| b.outdent_lines(),
            Key::CloseBracket if cmd => |b, _| b.indent_lines(),
            Key::K if cmd && sh => |b, _| b.delete_lines(),
            Key::Z if cmd && sh => |b, _| {
                b.redo();
            },
            Key::Z if cmd => |b, _| {
                b.undo();
            },
            Key::Y if cmd && !mac => |b, _| {
                b.redo();
            },
            _ => return Action::None,
        };
        if !look.editable {
            return Action::Refused;
        }
        edit(buf, look);
        Action::Moved
    }

    fn fold_at(&mut self, buf: &mut Buffer, line: usize, close: bool) {
        // The smallest fold around the line, so repeated presses go outwards.
        let hit = self
            .folds
            .iter()
            .filter(|f| f.start <= line && line <= f.end)
            .filter(|f| self.folded.contains(&f.start) != close)
            .min_by_key(|f| f.end - f.start)
            .copied();
        if let Some(f) = hit {
            if close {
                self.folded.insert(f.start);
            } else {
                self.folded.remove(&f.start);
            }
            self.after_folding(buf);
        }
    }

    // ---- The widget ----

    pub fn show(
        &mut self,
        ui: &mut Ui,
        id: Id,
        buf: &mut Buffer,
        look: &Look,
        marks: Marks<'_>,
    ) -> Output {
        let rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(rect);
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let digits = buf.len_lines().max(100).ilog10() as f32 + 1.0;
        let number_width = digits * self.char_width;
        let gutter =
            Rect::from_min_size(rect.min, vec2((number_width + 34.0).round(), rect.height()));
        let text = Rect::from_min_max(
            pos2(gutter.right() + 4.0, rect.top() + look.pad[0]),
            pos2(rect.right() - SCROLLBAR, rect.bottom() - look.pad[1]),
        );
        self.view = text.with_max_x(rect.right());
        self.sync(buf);
        self.restyle(ui, look, text.width() - 4.0);

        let mut out = Output {
            response,
            scrolled: false,
            refused: false,
        };
        let before = (self.top, self.offset);
        self.pointer(ui, buf, look, text, gutter, &mut out);
        self.keyboard(ui, id, buf, look, &mut out);
        self.sync(buf);

        if out.response.contains_pointer() {
            let d = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
            if d.y != 0.0 {
                self.scroll_by(ui, buf, -d.y);
                out.scrolled = true;
            }
            if d.x != 0.0 && !look.wrap {
                self.scroll_x -= d.x;
            }
        }
        if let Some((how, left)) = self.reveal.take() {
            self.do_reveal(ui, buf, how);
            if left > 1 {
                self.reveal = Some((Reveal::Nearest, left - 1));
                ui.ctx().request_repaint();
            }
        }
        // Following the caret counts as scrolling, so the preview follows as well.
        out.scrolled |= (self.top, self.offset) != before;
        self.clamp();
        self.scrollbars(ui, id, rect, text, look, &mut out);
        self.paint(ui, id, buf, look, marks, rect, text, gutter, &out.response);
        out
    }

    fn keyboard(&mut self, ui: &Ui, id: Id, buf: &mut Buffer, look: &Look, out: &mut Output) {
        if !out.response.has_focus() {
            self.preedit.clear();
            return;
        }
        let filter = EventFilter {
            tab: !self.tab_leaves,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        let owns_ime = ui.memory(|m| m.owns_ime_events(id));
        let events = ui.input(|i| i.filtered_events(&filter));
        for event in events {
            self.sync(buf);
            let action = match event {
                Event::Copy => {
                    ui.copy_text(buf.copy());
                    Action::Quiet
                }
                Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    ..
                } if self.tab_leaves => {
                    self.tab_leaves = false;
                    Action::Quiet
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if key != Key::Escape {
                        self.tab_leaves = false;
                    }
                    self.key(ui, buf, look, key, modifiers)
                }
                Event::Cut if look.editable => {
                    ui.copy_text(buf.cut());
                    Action::Moved
                }
                Event::Paste(t) if look.editable => {
                    buf.paste(&t.replace("\r\n", "\n").replace('\r', "\n"));
                    Action::Moved
                }
                Event::Text(t) if look.editable && !t.is_empty() && t != "\n" && t != "\r" => {
                    buf.insert(&t);
                    Action::Moved
                }
                Event::Ime(e) if owns_ime && look.editable => self.ime(buf, e),
                Event::Cut | Event::Paste(_) | Event::Text(_) if !look.editable => Action::Refused,
                _ => Action::None,
            };
            match action {
                Action::None => {}
                Action::Quiet => self.blink_from = ui.time(),
                Action::Scrolled => out.scrolled = true,
                Action::Refused => out.refused = true,
                Action::Moved => {
                    self.blink_from = ui.time();
                    self.reveal_caret(false);
                }
            }
        }
    }

    fn ime(&mut self, buf: &mut Buffer, e: egui::ImeEvent) -> Action {
        match e {
            egui::ImeEvent::Preedit { text, .. } => {
                if text.is_empty() && self.preedit.is_empty() {
                    return Action::None;
                }
                self.preedit = text;
            }
            egui::ImeEvent::Commit(text) => {
                self.preedit.clear();
                if text.is_empty() || text == "\n" || text == "\r" {
                    return Action::None;
                }
                buf.insert(&text);
            }
            egui::ImeEvent::DeleteSurrounding {
                before_chars,
                after_chars,
            } => {
                let at = buf.primary().head;
                let range =
                    at.saturating_sub(before_chars)..(at + after_chars).min(buf.len_chars());
                buf.replace_ranges(vec![(range, String::new())]);
            }
            _ => return Action::None,
        }
        Action::Moved
    }

    fn pointer(
        &mut self,
        ui: &Ui,
        buf: &mut Buffer,
        look: &Look,
        text: Rect,
        gutter: Rect,
        out: &mut Output,
    ) {
        let r = &out.response;
        let (pointer, m, time) = ui.input(|i| (i.pointer.clone(), i.modifiers, i.time));
        if let Some(p) = r.hover_pos() {
            let on_gutter = gutter.contains(p);
            ui.ctx().set_cursor_icon(match self.drag {
                Some(Drag::Text { moving: true, .. }) => CursorIcon::Grabbing,
                _ if on_gutter => CursorIcon::Default,
                _ => CursorIcon::Text,
            });
        }
        let Some(p) = pointer.interact_pos() else {
            return;
        };
        if pointer.primary_pressed() && r.is_pointer_button_down_on() {
            r.request_focus();
            ui.memory_mut(|m| m.interrupt_ime());
            self.preedit.clear();
            self.blink_from = time;
            let again = time - self.clicks.time < 0.4 && self.clicks.pos.distance(p) < 5.0;
            self.clicks = Clicks {
                time,
                pos: p,
                count: if again { self.clicks.count % 3 + 1 } else { 1 },
            };
            let spot = self.spot_at(ui, buf, text, p);
            if gutter.contains(p) {
                if p.x > gutter.right() - 18.0 && self.folds.iter().any(|f| f.start == spot.line) {
                    if !self.folded.remove(&spot.line) {
                        self.folded.insert(spot.line);
                    }
                    self.after_folding(buf);
                } else {
                    self.start_select(buf, buf.line_start(spot.line), Unit::Line, m);
                }
                return;
            }
            let at = self.position_at(ui, buf, spot);
            let inside = buf
                .selections()
                .iter()
                .any(|s| !s.is_caret() && s.range().contains(&at));
            if m.alt && !m.command {
                self.drag = Some(Drag::Rectangle {
                    from: pos2(p.x + self.scroll_x, p.y + self.offset),
                    top: self.top,
                });
                buf.select_one(Selection::caret(at));
            } else if self.clicks.count == 1
                && inside
                && look.editable
                && !m.any()
                && buf.selections().len() == 1
            {
                self.drag = Some(Drag::Text {
                    from: p,
                    moving: false,
                });
            } else {
                let unit = match self.clicks.count {
                    1 => Unit::Char,
                    2 => Unit::Word,
                    _ => Unit::Line,
                };
                self.start_select(buf, at, unit, m);
            }
        } else if pointer.primary_down() && self.drag.is_some() {
            // Past the edge the view follows the pointer.
            let over = if p.y < text.top() {
                p.y - text.top()
            } else if p.y > text.bottom() {
                p.y - text.bottom()
            } else {
                0.0
            };
            if over != 0.0 {
                self.scroll_by(ui, buf, over.clamp(-60.0, 60.0) * 0.4);
                ui.ctx().request_repaint();
            }
            if !look.wrap && p.x > text.right() {
                self.scroll_x += self.char_width;
            } else if p.x < text.left() {
                self.scroll_x = (self.scroll_x - self.char_width).max(0.0);
            }
            self.drag_to(ui, buf, text, p);
        } else if pointer.primary_released() {
            if let Some(Drag::Text { moving, .. }) = self.drag {
                let spot = self.spot_at(ui, buf, text, p);
                let at = self.position_at(ui, buf, spot);
                if moving {
                    let copy = if ui.ctx().os().is_mac() {
                        m.alt
                    } else {
                        m.ctrl
                    };
                    buf.drag_selection(at, copy);
                } else {
                    buf.select_one(Selection::caret(at));
                }
            }
            if self.drag.take().is_some() && !buf.primary().is_caret() {
                // Linux keeps the last selection for the middle mouse button.
                let s = buf.primary();
                if s.range().len() < 100_000 {
                    ui.ctx().send_cmd(egui::OutputCommand::TextSelectionSettled(
                        buf.text(s.range()),
                    ));
                }
            }
        }
        if r.secondary_clicked() {
            r.request_focus();
            let spot = self.spot_at(ui, buf, text, p);
            let at = self.position_at(ui, buf, spot);
            if !buf.selections().iter().any(|s| s.range().contains(&at)) {
                buf.select_one(Selection::caret(at));
            }
        }
        let pasted = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::MiddleClickPaste { pos, text } => Some((*pos, text.clone())),
                _ => None,
            })
        });
        if let Some((pos, t)) = pasted
            && r.contains_pointer()
        {
            if look.editable {
                let spot = self.spot_at(ui, buf, text, pos);
                let at = self.position_at(ui, buf, spot);
                buf.select_one(Selection::caret(at));
                buf.paste(&t.replace("\r\n", "\n").replace('\r', "\n"));
            } else {
                out.refused = true;
            }
        }
    }

    fn unit_range(buf: &Buffer, at: usize, unit: Unit) -> Range<usize> {
        match unit {
            Unit::Char => at..at,
            Unit::Word => buf.word_at(at),
            Unit::Line => {
                let l = buf.line_of(at);
                let end = if l + 1 < buf.len_lines() {
                    buf.line_start(l + 1)
                } else {
                    buf.len_chars()
                };
                buf.line_start(l)..end
            }
        }
    }

    fn start_select(&mut self, buf: &mut Buffer, at: usize, unit: Unit, m: Modifiers) {
        let mut anchor = Self::unit_range(buf, at, unit);
        let mut others = Vec::new();
        if m.shift {
            let a = buf.primary().anchor;
            anchor = a..a;
        } else if m.command {
            others = buf.selections().to_vec();
            // Clicking a caret that is already there takes it away.
            if others.len() > 1
                && let Some(i) = others.iter().position(|s| *s == Selection::caret(at))
            {
                others.remove(i);
                buf.select(others);
                return;
            }
        }
        self.drag = Some(Drag::Select {
            anchor,
            unit,
            others,
        });
        self.extend_select(buf, at);
    }

    fn extend_select(&mut self, buf: &mut Buffer, at: usize) {
        let Some(Drag::Select {
            anchor,
            unit,
            others,
        }) = &self.drag
        else {
            return;
        };
        let to = Self::unit_range(buf, at, *unit);
        let new = if to.start < anchor.start {
            Selection::new(anchor.end, to.start)
        } else {
            Selection::new(anchor.start, to.end.max(anchor.end))
        };
        // The newest comes last, which makes it the primary one.
        let all: Vec<_> = others.iter().copied().chain([new]).collect();
        if all.len() == 1 {
            buf.select_one(new);
        } else {
            buf.select(others.clone());
            buf.add_selection(new);
        }
    }

    fn drag_to(&mut self, ui: &Ui, buf: &mut Buffer, text: Rect, p: Pos2) {
        match &mut self.drag {
            Some(Drag::Select { .. }) => {
                let spot = self.spot_at(ui, buf, text, p);
                let at = self.position_at(ui, buf, spot);
                self.extend_select(buf, at);
            }
            Some(Drag::Text { from, moving }) => {
                *moving |= from.distance(p) > 4.0;
            }
            Some(Drag::Rectangle { from, top }) => {
                let (from, top) = (*from, *top);
                // Undo the scrolling that has happened since the drag began.
                let shift = (self.heights.before(self.top) as f64 - self.heights.before(top) as f64)
                    as f32
                    * self.row_height
                    + self.offset;
                let start = pos2(from.x - self.scroll_x, from.y - shift);
                let a = self.spot_at(ui, buf, text, start);
                let b = self.spot_at(ui, buf, text, p);
                let (first, last) = if (a.line, a.row) <= (b.line, b.row) {
                    (a, b)
                } else {
                    (b, a)
                };
                let mut out = Vec::new();
                let (mut line, mut row) = (first.line, first.row);
                loop {
                    let mut at = |x| self.position_at(ui, buf, Spot { line, row, x });
                    out.push(Selection::new(at(a.x), at(b.x)));
                    if (line, row) >= (last.line, last.row) || out.len() > 10_000 {
                        break;
                    }
                    let next = self.step(ui, buf, line, row, 1);
                    if next == (line, row) {
                        break;
                    }
                    (line, row) = next;
                }
                // Rows too short to reach the rectangle only get a caret if all are.
                if out.iter().any(|s| !s.is_caret()) {
                    out.retain(|s| !s.is_caret());
                }
                buf.select(out);
            }
            None => {}
        }
    }

    fn scrollbars(
        &mut self,
        ui: &Ui,
        id: Id,
        rect: Rect,
        text: Rect,
        look: &Look,
        out: &mut Output,
    ) {
        let total = self.max_y() + f64::from(self.view.height());
        let rect = rect
            .with_min_y(self.view.top())
            .with_max_y(self.view.bottom());
        let mut bar = rect.with_min_x(rect.right() - SCROLLBAR);
        let widest = self.heights.longest.min(LONG_LINE as u32) as f32 * self.char_width + 40.0;
        let sideways = !look.wrap && widest > text.width();
        if sideways {
            bar.max.y -= SCROLLBAR;
        }
        if total > f64::from(self.view.height()) + 1.0 {
            let size = f64::from(self.view.height()) / total;
            let at = self.y() / total;
            if let Some(to) = scrollbar(ui, id.with("bar"), bar, look.theme, at, size, true) {
                self.scroll_to_y((to * total) as f32);
                out.scrolled = true;
            }
        }
        if sideways {
            let bar = Rect::from_min_max(
                pos2(text.left(), rect.bottom() - SCROLLBAR),
                pos2(rect.right() - SCROLLBAR, rect.bottom()),
            );
            let w = f64::from(widest);
            let (at, size) = (f64::from(self.scroll_x) / w, f64::from(text.width()) / w);
            if let Some(to) = scrollbar(ui, id.with("hbar"), bar, look.theme, at, size, false) {
                self.scroll_x = (to * w) as f32;
            }
            self.scroll_x = self.scroll_x.clamp(0.0, widest - text.width());
        } else {
            self.scroll_x = 0.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        ui: &Ui,
        id: Id,
        buf: &Buffer,
        look: &Look,
        marks: Marks<'_>,
        rect: Rect,
        text: Rect,
        gutter: Rect,
        response: &Response,
    ) {
        let t = look.theme;
        let painter = ui.painter_at(rect);
        let clip = Rect::from_min_max(
            pos2(gutter.right(), rect.top()),
            pos2(text.right(), rect.bottom()),
        );
        let inner = painter.with_clip_rect(clip.intersect(ui.clip_rect()));
        let focused = response.has_focus();
        let sels = buf.selections();
        let rh = self.row_height;
        let primary = buf.primary();
        let caret_line = buf.line_of(primary.head);
        let brackets = self.brackets_near(buf);
        let needle = occurrence_needle(buf);
        let number_font = FontId::new(look.size - 1.0, look.font.clone());
        let big = buf.len_chars() > 4_000_000;

        let mut y = text.top() - self.offset;
        let mut line = self.top;
        while y > rect.top()
            && let Some(above) = (0..line).rev().find(|&l| !self.heights.hidden(l))
        {
            line = above;
            y -= self.row_count(ui, buf, line) as f32 * rh;
        }
        let first = line;
        let mut last = line;
        let mut carets = Vec::new();
        while y < rect.bottom() && line < buf.len_lines() {
            let rows = self.row_count(ui, buf, line);
            if rows == 0 {
                line += 1;
                continue;
            }
            let start = buf.line_start(line);
            let end = buf.line_end(line);
            let bottom = y + rows as f32 * rh;
            if line == caret_line && focused && sels.len() == 1 && !big {
                let r = Rect::from_min_max(pos2(rect.left() + 6.0, y), pos2(text.right(), bottom));
                crate::paint::round(&painter, r, style::step::CHIP, crate::paint::lift(t, 0.32));
            }
            // Backgrounds first, then text, then carets.
            let first_mark = marks.found.partition_point(|r| r.end < start);
            for (i, r) in marks.found.iter().enumerate().skip(first_mark) {
                if r.start > end {
                    break;
                }
                let on = marks.current == Some(i);
                let fill = color(t.warning).gamma_multiply(if on { 0.6 } else { 0.25 });
                self.fill(ui, &inner, buf, line, r.clone(), y, text, fill, false);
            }
            if let Some(needle) = &needle
                && !big
                && !self.is_long(line)
            {
                let s = buf.line(line).to_string();
                for (b, _) in s.match_indices(needle.as_str()) {
                    let from = start + s[..b].chars().count();
                    let r = from..from + needle.chars().count();
                    if r != primary.range() {
                        let fill = color(t.accent).gamma_multiply(0.18);
                        self.fill(ui, &inner, buf, line, r, y, text, fill, false);
                    }
                }
            }
            for s in sels.iter().filter(|s| !s.is_caret()) {
                if s.start() <= end && s.end() > start {
                    let strength = if focused { 1.0 } else { 0.6 };
                    let fill = color(t.selection).gamma_multiply(strength);
                    self.fill(
                        ui,
                        &inner,
                        buf,
                        line,
                        s.range(),
                        y,
                        text,
                        fill,
                        s.end() > end,
                    );
                }
            }
            if let Some((a, b)) = brackets {
                for p in [a, b].into_iter().filter(|p| (start..end).contains(p)) {
                    let fill = color(t.accent).gamma_multiply(0.3);
                    self.fill(ui, &inner, buf, line, p..p + 1, y, text, fill, false);
                }
            }
            let x = text.left() - self.scroll_x;
            if self.is_long(line) {
                let from = ((rect.top() - y) / rh).max(0.0) as usize;
                let to = (((rect.bottom() - y) / rh).ceil() as usize).min(rows);
                for row in from..to {
                    let g = self.long_row(ui, buf, line, row);
                    inner.galley(pos2(x, y + row as f32 * rh), g, Color32::PLACEHOLDER);
                }
            } else {
                let g = self.galley(ui, buf, line);
                if self.folded.contains(&line) {
                    let end = g.rows.last().map_or(0.0, |r| r.rect().right());
                    let at = pos2(x + end + 8.0, bottom - rh + 3.0);
                    let g = painter.layout_no_wrap(
                        "•••".into(),
                        number_font.clone(),
                        color(t.fg_muted),
                    );
                    let pill = Rect::from_min_size(at, vec2(g.size().x + 10.0, rh - 6.0));
                    inner.rect_filled(pill, 4.0, color(t.bg_raised));
                    inner.galley(pill.center() - g.size() / 2.0, g, color(t.fg_muted));
                }
                inner.galley(pos2(x, y), g, Color32::PLACEHOLDER);
            }
            for s in sels {
                if (start..=end).contains(&s.head) {
                    let (row, cx) = self.place(ui, buf, line, s.head - start);
                    let at = pos2(x + cx, y + row as f32 * rh);
                    carets.push((*s == primary, Rect::from_min_size(at, vec2(2.0, rh))));
                }
            }
            self.paint_gutter(
                ui,
                &painter,
                look,
                &number_font,
                gutter,
                line,
                y,
                line == caret_line,
            );
            y = bottom;
            last = line + 1;
            line += 1;
        }
        self.visible = first..last.max(first + 1);
        // Keep some layouts near the view and drop the rest.
        if self.jobs.len() > 2000 {
            let keep = first.saturating_sub(300)..last + 300;
            self.jobs.retain(|l, _| keep.contains(l));
        }
        if let Some(Drag::Text { moving: true, .. }) = self.drag
            && let Some(p) = ui.pointer_hover_pos()
        {
            let spot = self.spot_at(ui, buf, text, p);
            let at = self.position_at(ui, buf, spot);
            let (l, c) = buf.line_col(at);
            let (row, cx) = self.place(ui, buf, l, c);
            let above: f32 = (self.top..l)
                .map(|l| shown(self.heights.rows[l]) as f32)
                .sum();
            let top = text.top() - self.offset + (above + row as f32) * rh;
            let r = Rect::from_min_size(pos2(text.left() - self.scroll_x + cx, top), vec2(2.0, rh));
            inner.rect_filled(r, 0.0, color(t.accent));
        }
        if focused {
            self.paint_carets(ui, id, &inner, look, &carets, rect);
        }
        self.describe(ui, id, buf, look);
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        &mut self,
        ui: &Ui,
        painter: &egui::Painter,
        buf: &Buffer,
        line: usize,
        range: Range<usize>,
        y: f32,
        text: Rect,
        fill: Color32,
        newline: bool,
    ) {
        let start = buf.line_start(line);
        let len = buf.line_len(line);
        let from = range.start.saturating_sub(start).min(len);
        let to = (range.end.saturating_sub(start)).min(len);
        let (r0, x0) = self.place(ui, buf, line, from);
        let (r1, x1) = self.place(ui, buf, line, to);
        let left = text.left() - self.scroll_x;
        let rh = self.row_height;
        // A line can have more rows than fit on screen many times over.
        let clip = painter.clip_rect();
        let seen = ((clip.top() - y) / rh).max(0.0) as usize
            ..=((clip.bottom() - y) / rh).max(0.0) as usize;
        for row in r0.max(*seen.start())..=r1.min(*seen.end()) {
            let a = if row == r0 { x0 } else { 0.0 };
            let mut b = if row == r1 {
                x1
            } else {
                let cols = self.row_cols(ui, buf, line, row);
                if self.is_long(line) {
                    let g = self.long_row(ui, buf, line, row);
                    glyph_edge(&g, 0, cols.len())
                } else {
                    let g = self.galley(ui, buf, line);
                    glyph_edge(&g, row, cols.len())
                }
            };
            if newline && row == r1 {
                b += self.char_width * 0.6;
            }
            let top = y + row as f32 * rh;
            painter.rect_filled(
                Rect::from_min_max(pos2(left + a, top), pos2(left + b.max(a + 1.0), top + rh)),
                2.0,
                fill,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_gutter(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        look: &Look,
        font: &FontId,
        gutter: Rect,
        line: usize,
        y: f32,
        current: bool,
    ) {
        let t = look.theme;
        let fg = if current { t.fg_primary } else { t.fg_muted };
        painter.text(
            pos2(gutter.right() - 22.0, y + self.row_height / 2.0),
            egui::Align2::RIGHT_CENTER,
            line + 1,
            font.clone(),
            color(fg),
        );
        let i = self.folds.partition_point(|f| f.start < line);
        if self.folds.get(i).is_some_and(|f| f.start == line) {
            let closed = self.folded.contains(&line);
            let near = ui.rect_contains_pointer(gutter);
            if closed || near {
                let icon = if closed {
                    crate::icons::CHEVRON_RIGHT
                } else {
                    crate::icons::CHEVRON_DOWN
                };
                painter.text(
                    pos2(gutter.right() - 9.0, y + self.row_height / 2.0),
                    egui::Align2::CENTER_CENTER,
                    icon,
                    style::icon_font(12.0),
                    color(if closed { t.accent } else { t.fg_muted }),
                );
            }
        }
    }

    fn paint_carets(
        &self,
        ui: &Ui,
        id: Id,
        painter: &egui::Painter,
        look: &Look,
        carets: &[(bool, Rect)],
        rect: Rect,
    ) {
        let phase = (ui.time() - self.blink_from) / BLINK;
        let window_focused = ui.input(|i| i.focused);
        if window_focused {
            let next = (phase.floor() + 1.0 - phase) * BLINK;
            ui.ctx().request_repaint_after_secs(next as f32 + 0.01);
        }
        let on = (phase as i64) % 2 == 0;
        for (_, r) in carets {
            if on && window_focused {
                painter.rect_filled(*r, 0.0, color(look.theme.fg_primary));
            }
        }
        let Some((_, at)) = carets.iter().find(|c| c.0).or(carets.first()) else {
            return;
        };
        if !self.preedit.is_empty() {
            // Drawn over the text: it isn't part of the document until it is accepted.
            let font = FontId::new(look.size, look.font.clone());
            let g =
                painter.layout_no_wrap(self.preedit.clone(), font, color(look.theme.fg_primary));
            let r = Rect::from_min_size(at.min, vec2(g.size().x + 2.0, at.height()));
            painter.rect_filled(r, 0.0, color(look.theme.bg_raised));
            painter.hline(
                r.x_range(),
                r.bottom() - 2.0,
                Stroke::new(1.0, color(look.theme.accent)),
            );
            painter.galley(
                pos2(r.left(), r.center().y - g.size().y / 2.0),
                g,
                Color32::PLACEHOLDER,
            );
        }
        if ui.memory(|m| m.owns_ime_events(id)) && look.editable {
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Normal,
                    rect,
                    cursor_rect: *at,
                    should_interrupt_composition: false,
                });
            });
        }
    }

    fn brackets_near(&mut self, buf: &Buffer) -> Option<(usize, usize)> {
        let key = (buf.revision(), buf.primary().head);
        if self.brackets.is_none_or(|b| (b.0, b.1) != key) {
            self.brackets = Some((key.0, key.1, buf.matching_bracket()));
        }
        self.brackets.and_then(|b| b.2)
    }

    /// Tells screen readers about the line with the caret, and where the caret is in it.
    fn describe(&mut self, ui: &Ui, id: Id, buf: &Buffer, look: &Look) {
        let (line, col) = buf.line_col(buf.primary().head);
        let made = ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(accesskit::Role::MultilineTextInput);
            n.set_label("Editor");
            n.set_description(format!("Line {} of {}", line + 1, buf.len_lines()));
            if !look.editable {
                n.set_read_only();
            }
        });
        if made.is_none() || self.is_long(line) || self.heights.hidden(line) {
            return;
        }
        let g = self.galley(ui, buf, line);
        let anchor = buf
            .primary()
            .anchor
            .clamp(buf.line_start(line), buf.line_end(line))
            - buf.line_start(line);
        let cursor = |c: usize| egui::text::CCursor::new(c);
        egui::text_selection::accesskit_text::update_accesskit_for_text_widget(
            ui.ctx(),
            id,
            Some(egui::text::CCursorRange::two(cursor(anchor), cursor(col))),
            egui::emath::TSTransform::from_translation(self.view.min.to_vec2()),
            &g,
        );
    }
}

enum Action {
    None,
    /// Handled, and the view should stay where it is.
    Quiet,
    Moved,
    Scrolled,
    Refused,
}

fn byte(i: usize) -> egui::epaint::text::ByteIndex {
    egui::epaint::text::ByteIndex(i)
}

/// The right edge of the first `n` glyphs of a row.
fn glyph_edge(g: &Galley, row: usize, n: usize) -> f32 {
    let Some(r) = g.rows.get(row) else {
        return 0.0;
    };
    // Marks can be placed to the left of the letter they belong to, hence the maximum
    // over the last few glyphs rather than just the last.
    let n = n.min(r.glyphs.len());
    r.glyphs[n.saturating_sub(8)..n]
        .iter()
        .map(|g| g.max_x())
        .fold(0.0, f32::max)
}

/// Replaces characters that would be invisible, or that reorder the text around them to
/// disguise what it says.
fn visible_char(c: char) -> (char, bool) {
    match c {
        '\0'..='\u{1f}' => (char::from_u32(0x2400 + c as u32).unwrap_or('?'), true),
        '\u{7f}' => ('\u{2421}', true),
        '\u{80}'..='\u{9f}'
        | '\u{ad}'
        | '\u{200b}'
        | '\u{200e}'
        | '\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{2069}'
        | '\u{feff}' => ('·', true),
        c => (c, false),
    }
}

/// The selected text, if it is worth pointing out elsewhere.
fn occurrence_needle(buf: &Buffer) -> Option<String> {
    let s = buf.primary();
    let len = s.range().len();
    if !(1..=MAX_OCCURRENCE).contains(&len) || buf.selections().len() > 1 {
        return None;
    }
    let t = buf.text(s.range());
    (!t.contains('\n') && !t.trim().is_empty()).then_some(t)
}

/// A scroll bar. Returns the new position, as a fraction, while it is being dragged.
pub fn scrollbar(
    ui: &Ui,
    id: Id,
    rect: Rect,
    theme: &Theme,
    at: f64,
    size: f64,
    vertical: bool,
) -> Option<f64> {
    let r = ui.interact(rect, id, Sense::click_and_drag());
    let along = |p: Pos2| {
        f64::from(if vertical {
            p.y - rect.top()
        } else {
            p.x - rect.left()
        })
    };
    let length = f64::from(if vertical {
        rect.height()
    } else {
        rect.width()
    });
    let thumb = (length * size).clamp(24.0_f64.min(length), length);
    let travel = (length - thumb).max(1.0);
    let scale = (1.0 - size).max(f64::EPSILON);
    let start = (at / scale).clamp(0.0, 1.0) * travel;
    let mut result = None;
    if let Some(p) = r.interact_pointer_pos()
        && r.is_pointer_button_down_on()
    {
        let grab = id.with("grab");
        if ui.input(|i| i.pointer.primary_pressed()) {
            let inside = (start..=start + thumb).contains(&along(p));
            let offset = if inside {
                along(p) - start
            } else {
                thumb / 2.0
            };
            ui.data_mut(|d| d.insert_temp(grab, offset));
        }
        let offset = ui.data(|d| d.get_temp(grab)).unwrap_or(thumb / 2.0);
        result = Some(((along(p) - offset) / travel).clamp(0.0, 1.0) * scale);
    }
    let hot = r.hovered() || r.dragged();
    let (a, b) = (start as f32, (start + thumb) as f32);
    let bar = if vertical {
        Rect::from_min_max(
            pos2(rect.left() + 3.0, rect.top() + a + 2.0),
            pos2(rect.right() - 3.0, rect.top() + b - 2.0),
        )
    } else {
        Rect::from_min_max(
            pos2(rect.left() + a + 2.0, rect.top() + 3.0),
            pos2(rect.left() + b - 2.0, rect.bottom() - 3.0),
        )
    };
    let fill = color(theme.fg_muted).gamma_multiply(if hot { 0.8 } else { 0.4 });
    ui.painter().rect_filled(bar, 3.0, fill);
    result
}
