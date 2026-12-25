//! The rendered view of a Markdown document.
//!
//! Only blocks near the visible part are laid out. As in the editor, the position is a
//! block and an offset into it, so measuring a block for the first time never makes the
//! page jump.

use crate::editor::scrollbar;
use crate::icons;
use crate::images::{Images, Picture, local_path};
use crate::paint::{self, Glass, fill};
use crate::style::{self, color, step::CONTROL, text_format, ui_font};
use eframe::egui::{
    self, Align, Color32, CursorIcon, FontId, Galley, Id, Label, Layout, Margin, Pos2, Rect,
    Response, Role, Sense, Shape, Stroke, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    text_selection::LabelSelectionState,
    vec2,
};
use nsp_core::blocks::{self, AlertKind, Block, Code, Inline, Item, Node, Row};
use nsp_core::frontmatter::Entry;
use nsp_core::markdown::{ID_PREFIX, Rendered};
use nsp_core::theme::{Rgb, Theme};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

const COLUMN: f32 = 860.0;
const TEXT: f32 = 15.0;
const GAP: f32 = 16.0;
const TOP: f32 = 26.0;
const BOTTOM: f32 = 80.0;
/// Code is painted in pieces of this many lines, so a huge block costs what is visible.
const CODE_CHUNK: usize = 60;

#[derive(Default)]
pub struct PreviewOutput {
    pub scrolled: bool,
    /// A link was followed. Links inside the document are handled here already.
    pub link: Option<String>,
}

#[derive(Default)]
pub struct Preview {
    data: Option<Arc<Rendered>>,
    heights: Vec<f32>,
    known: Vec<bool>,
    width: f32,
    top: usize,
    offset: f32,
    /// A position given as a share of the top block, resolved once that is measured.
    share: Option<f32>,
    /// Heights of nested blocks, by address. Valid for as long as `data` is.
    nested: HashMap<usize, f32>,
    /// Column widths of tables by address, and the room they were made for. Also only
    /// valid for as long as `data` is.
    columns: HashMap<usize, (f32, Arc<Vec<f32>>)>,
    open: HashMap<String, bool>,
    goto: Option<String>,
    goto_y: Option<f32>,
}

struct Cx<'a> {
    theme: &'a Theme,
    images: &'a mut Images,
    folder: Option<&'a Path>,
    out: PreviewOutput,
    clip: Rect,
    /// Text size and colour of the current surroundings.
    size: f32,
    fg: Color32,
    center: bool,
}

impl Preview {
    pub fn set(&mut self, data: Arc<Rendered>) {
        let old = self.data.replace(Arc::clone(&data));
        self.nested.clear();
        self.columns.clear();
        let n = self.count();
        // Unchanged blocks at the start and the end keep their measured heights.
        let (mut heights, mut known) = (vec![0.0; n], vec![false; n]);
        if let Some(old) = old {
            let lead = usize::from(data.frontmatter.is_some());
            let old_lead = usize::from(old.frontmatter.is_some());
            let same = old
                .blocks
                .iter()
                .zip(&data.blocks)
                .take_while(|(a, b)| a.block == b.block)
                .count();
            if lead == old_lead && self.heights.len() == old.blocks.len() + lead {
                let head = same + lead;
                heights[..head].copy_from_slice(&self.heights[..head]);
                known[..head].copy_from_slice(&self.known[..head]);
                let left = (old.blocks.len() - same).min(data.blocks.len() - same);
                let tail = old
                    .blocks
                    .iter()
                    .rev()
                    .zip(data.blocks.iter().rev())
                    .take(left)
                    .take_while(|(a, b)| a.block == b.block)
                    .count();
                let from = self.heights.len() - tail;
                heights[n - tail..].copy_from_slice(&self.heights[from..]);
                known[n - tail..].copy_from_slice(&self.known[from..]);
                if self.top >= from {
                    self.top = self.top - from + n - tail;
                }
            }
        }
        self.heights = heights;
        self.known = known;
        self.top = self.top.min(n.saturating_sub(1));
    }

    fn count(&self) -> usize {
        self.data
            .as_ref()
            .map_or(0, |d| d.blocks.len() + usize::from(d.frontmatter.is_some()))
    }

    fn node(&self, i: usize) -> Option<&Node> {
        let d = self.data.as_ref()?;
        i.checked_sub(usize::from(d.frontmatter.is_some()))
            .and_then(|i| d.blocks.get(i))
    }

    /// First source line of a block, starting at 1.
    fn line_of(&self, i: usize) -> usize {
        self.node(i).map_or(1, |n| n.line)
    }

    fn next_line(&self, i: usize) -> usize {
        let line = self.line_of(i);
        (i + 1..self.count())
            .map(|j| self.line_of(j))
            .find(|&l| l > line)
            .or_else(|| self.node(i).map(|n| n.end_line + 1))
            .unwrap_or(line + 1)
            .max(line + 1)
    }

    /// The source line at the top of the view, starting at 0, with a fraction.
    pub fn top_line(&self) -> f32 {
        let (l, n) = (self.line_of(self.top), self.next_line(self.top));
        let h = self.heights.get(self.top).copied().unwrap_or(1.0).max(1.0);
        let share = self.share.unwrap_or(self.offset / h).clamp(0.0, 1.0);
        l as f32 - 1.0 + share * (n - l) as f32
    }

    pub fn scroll_to_line(&mut self, line: f32) {
        let line = line + 1.0;
        let i = (0..self.count())
            .rev()
            .find(|&i| {
                let l = self.line_of(i);
                l > 0 && l as f32 <= line
            })
            .unwrap_or(0);
        let (l, n) = (self.line_of(i) as f32, self.next_line(i) as f32);
        self.top = i;
        // The first line of the document means the very top, margin included.
        self.share = Some(if line <= 1.0 {
            0.0
        } else {
            ((line - l) / (n - l)).clamp(0.0, 1.0)
        });
    }

    /// Scrolls to a heading or footnote.
    pub fn go_to(&mut self, anchor: &str) {
        let has = |n: &Node| contains_anchor(n, anchor);
        if let Some(i) = (0..self.count()).find(|&i| self.node(i).is_some_and(has)) {
            self.top = i;
            self.offset = 0.0;
            self.share = None;
            self.goto = Some(anchor.to_owned());
            self.goto_y = None;
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        images: &mut Images,
        folder: Option<&Path>,
        pad: [f32; 2],
    ) -> PreviewOutput {
        let all = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(all);
        let back = ui.interact(all, id, Sense::click());
        // Scrolling works in the part that nothing covers. The rest is drawn as well.
        let rect = all
            .with_min_y(all.top() + pad[0])
            .with_max_y(all.bottom() - pad[1]);
        back.widget_info(|| WidgetInfo::labeled(Role::Document, true, "Preview"));
        let Some(data) = self.data.clone() else {
            return PreviewOutput::default();
        };
        let width = (rect.width() - 60.0).clamp(80.0, COLUMN);
        if (self.width - width).abs() > 0.5 {
            // Hold the place by share, because every height is about to change.
            let h = self.heights.get(self.top).copied().unwrap_or(1.0).max(1.0);
            self.share.get_or_insert(self.offset / h);
            self.width = width;
            self.known.fill(false);
            self.nested.clear();
        }
        let left = (rect.left() + (rect.width() - width) / 2.0).round();
        let mut cx = Cx {
            theme,
            images,
            folder,
            out: PreviewOutput::default(),
            clip: all,
            size: TEXT,
            fg: color(theme.fg_primary),
            center: false,
        };
        for i in 0..self.heights.len() {
            if !self.known[i] {
                self.heights[i] = self.node(i).map_or(60.0, |n| estimate(n, width));
            }
        }
        if let Some(share) = self.share.take() {
            let h = self.measure(ui, &mut cx, &data, self.top, left);
            self.offset = share * h;
        }
        self.scroll(ui, &mut cx, &data, &back, left, rect);

        let mut y = rect.top() - self.offset;
        let mut i = self.top;
        while y > all.top() && i > 0 {
            i -= 1;
            y -= self.measure(ui, &mut cx, &data, i, left);
        }
        while y < all.bottom() && i < self.heights.len() {
            let at = pos2(left, y);
            let h = self.block_at(ui, &mut cx, &data, i, at, false);
            self.heights[i] = h;
            self.known[i] = true;
            y += h;
            i += 1;
        }
        if let Some(target) = self.goto_y.take() {
            self.goto = None;
            self.offset += target - rect.top() - 12.0;
            ui.ctx().request_repaint();
        } else if self.goto.is_some() {
            ui.ctx().request_repaint();
        }
        self.bar(ui, id, theme, rect, &mut cx);
        if let Some(a) = cx.out.link.take_if(|l| l.starts_with('#')) {
            self.go_to(a[1..].strip_prefix(ID_PREFIX).unwrap_or(&a[1..]));
            ui.ctx().request_repaint();
            cx.out.scrolled = true;
        }
        cx.out
    }

    fn scroll(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        data: &Rendered,
        back: &Response,
        left: f32,
        rect: Rect,
    ) {
        let mut dy = 0.0;
        if ui.rect_contains_pointer(rect) {
            dy -= ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
        }
        if back.clicked() {
            back.request_focus();
        }
        if back.has_focus() {
            let filter = egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(back.id, filter));
            let page = rect.height() - 40.0;
            ui.input(|i| {
                for (key, by) in [
                    (egui::Key::ArrowDown, 48.0),
                    (egui::Key::ArrowUp, -48.0),
                    (egui::Key::PageDown, page),
                    (egui::Key::Space, page),
                    (egui::Key::PageUp, -page),
                    (egui::Key::Home, f32::NEG_INFINITY),
                    (egui::Key::End, f32::INFINITY),
                ] {
                    if i.key_pressed(key) {
                        dy += by;
                    }
                }
            });
        }
        if dy != 0.0 {
            cx.out.scrolled = true;
        }
        if dy.is_infinite() {
            self.offset = 0.0;
            self.top = if dy < 0.0 {
                0
            } else {
                self.heights.len().saturating_sub(1)
            };
        } else {
            self.offset += dy;
        }
        while self.offset < 0.0 {
            if self.top == 0 {
                self.offset = 0.0;
                break;
            }
            self.top -= 1;
            self.offset += self.measure(ui, cx, data, self.top, left);
        }
        while self.top + 1 < self.heights.len() {
            let h = self.measure(ui, cx, data, self.top, left);
            if self.offset < h {
                break;
            }
            self.offset -= h;
            self.top += 1;
        }
        // Don't scroll past the end: step back until the last block touches the bottom.
        let mut below = -self.offset;
        let mut i = self.top;
        while i < self.heights.len() && below < rect.height() {
            below += self.measure(ui, cx, data, i, left);
            i += 1;
        }
        let mut missing = rect.height() - below;
        while missing > 0.5 && (self.top > 0 || self.offset > 0.0) {
            let step = missing.min(self.offset);
            self.offset -= step;
            missing -= step;
            if missing > 0.5 && self.top > 0 {
                self.top -= 1;
                self.offset = self.measure(ui, cx, data, self.top, left);
            }
        }
    }

    fn bar(&mut self, ui: &Ui, id: Id, theme: &Theme, rect: Rect, cx: &mut Cx<'_>) {
        let total: f32 = self.heights.iter().sum();
        if total <= rect.height() + 1.0 {
            return;
        }
        let track = Rect::from_min_max(pos2(rect.right() - 12.0, rect.top()), rect.max);
        let before: f32 = self.heights[..self.top].iter().sum::<f32>() + self.offset;
        let (at, size) = (f64::from(before / total), f64::from(rect.height() / total));
        if let Some(to) = scrollbar(ui, id.with("bar"), track, theme, at, size, true) {
            let mut y = to as f32 * total;
            self.top = 0;
            for (i, h) in self.heights.iter().enumerate() {
                self.top = i;
                if y < *h {
                    break;
                }
                y -= h;
            }
            self.offset = y;
            cx.out.scrolled = true;
            ui.ctx().request_repaint();
        }
    }

    fn measure(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        data: &Rendered,
        i: usize,
        left: f32,
    ) -> f32 {
        if i < self.known.len() && !self.known[i] {
            let below = pos2(left, cx.clip.bottom() + 1000.0);
            self.heights[i] = self.block_at(ui, cx, data, i, below, true);
            self.known[i] = true;
        }
        self.heights.get(i).copied().unwrap_or(0.0)
    }

    fn block_at(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        data: &Rendered,
        i: usize,
        at: Pos2,
        unseen: bool,
    ) -> f32 {
        let lead = usize::from(data.frontmatter.is_some());
        let node = i.checked_sub(lead).and_then(|i| data.blocks.get(i));
        let above = if i == 0 {
            TOP
        } else {
            match node.map(|n| &n.block) {
                Some(Block::Heading { level, .. }) if *level <= 2 => 20.0,
                Some(Block::Heading { .. }) => 10.0,
                _ => 0.0,
            }
        };
        let below = if i + 1 == self.heights.len() {
            BOTTOM
        } else {
            GAP
        };
        let area = Rect::from_min_size(at + vec2(0.0, above), vec2(self.width, f32::INFINITY));
        let mut b = UiBuilder::new()
            .id_salt((i, unseen))
            .max_rect(area)
            .layout(Layout::top_down(Align::Min));
        if unseen {
            b = b.invisible();
        }
        let mut child = ui.new_child(b);
        child.set_clip_rect(cx.clip.intersect(ui.clip_rect()));
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        child.set_width(self.width);
        let out = std::mem::take(&mut cx.out);
        match (node, &data.frontmatter) {
            (Some(n), _) => self.draw(&mut child, cx, n),
            (None, Some(f)) => self.frontmatter(&mut child, cx, f),
            _ => {}
        }
        // Following a link while measuring is impossible, but scrolling is not.
        cx.out.scrolled |= out.scrolled;
        cx.out.link = cx.out.link.take().or(out.link);
        above + child.min_rect().height() + below
    }

    // ---- Blocks ----

    fn nodes(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, nodes: &[Node], gap: f32) {
        for (i, n) in nodes.iter().enumerate() {
            if i > 0 {
                ui.add_space(gap);
            }
            let key = std::ptr::from_ref(n) as usize;
            self.cached(ui, cx, key, i, |s, ui, cx| s.draw(ui, cx, n));
        }
    }

    /// Skips what is out of view once its height is known.
    fn cached(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        key: usize,
        salt: usize,
        f: impl FnOnce(&mut Self, &mut Ui, &mut Cx<'_>),
    ) {
        let at = ui.cursor().min;
        if let Some(&h) = self.nested.get(&key)
            && self.goto.is_none()
            && (at.y > cx.clip.bottom() || at.y + h < cx.clip.top())
        {
            ui.allocate_space(vec2(ui.available_width(), h));
            return;
        }
        let r = ui.push_id(salt, |ui| f(self, ui, cx));
        self.nested.insert(key, r.response.rect.height());
    }

    fn draw(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, n: &Node) {
        let top = ui.cursor().top();
        if let Some(g) = &self.goto
            && self.goto_y.is_none()
            && n.anchors.iter().any(|a| a == g)
        {
            self.goto_y = Some(top);
        }
        let t = cx.theme;
        let was = cx.center;
        cx.center |= n.center;
        match &n.block {
            Block::Paragraph(c) => self.text(ui, cx, c, 400.0),
            Block::Heading { level, content } => {
                let scale = [1.9, 1.5, 1.25, 1.08, 0.98, 0.92][usize::from(*level).clamp(1, 6) - 1];
                let (size, fg) = (cx.size, cx.fg);
                cx.size = (TEXT * scale).round();
                if *level == 6 {
                    cx.fg = color(t.fg_secondary);
                }
                self.text(ui, cx, content, 680.0);
                (cx.size, cx.fg) = (size, fg);
                if *level <= 2 {
                    ui.add_space(9.0);
                    let r = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
                    ui.painter()
                        .hline(r.x_range(), r.center().y, Stroke::new(1.0, paint::edge(t)));
                }
            }
            Block::Code(c) => self.code(ui, cx, c),
            Block::Rule => {
                let r = ui.allocate_space(vec2(ui.available_width(), 17.0)).1;
                ui.painter()
                    .hline(r.x_range(), r.center().y, Stroke::new(1.0, paint::edge(t)));
            }
            Block::Quote(body) => {
                let colors = paint::accent_colors(t);
                self.panel(ui, cx, colors, |s, ui, cx| {
                    let fg = std::mem::replace(&mut cx.fg, color(cx.theme.fg_secondary));
                    s.nodes(ui, cx, body, 10.0);
                    cx.fg = fg;
                });
            }
            Block::Alert { kind, title, body } => {
                let (tint, icon) = match kind {
                    AlertKind::Note => (t.accent, icons::INFO),
                    AlertKind::Tip => (t.success, icons::LIGHTBULB),
                    AlertKind::Important => (Rgb(0xa8, 0x55, 0xf7), icons::MESSAGE_SQUARE_WARNING),
                    AlertKind::Warning => (t.warning, icons::TRIANGLE_ALERT),
                    AlertKind::Caution => (t.danger, icons::OCTAGON_ALERT),
                };
                let tint = color(tint);
                self.panel(ui, cx, [tint, tint], |s, ui, cx| {
                    let mut job = style::rich(title.as_str(), 14.0, 650.0, tint);
                    let mut mark = LayoutJob::single_section(
                        icon.to_string(),
                        TextFormat::simple(style::icon_font(15.0), tint),
                    );
                    mark.append(&job.text, 9.0, job.sections.remove(0).format);
                    ui.add(Label::new(mark).selectable(false));
                    ui.add_space(6.0);
                    s.nodes(ui, cx, body, 10.0);
                });
            }
            Block::List { start, items } => self.list(ui, cx, *start, items),
            Block::Table { align, rows } => self.table(ui, cx, align, rows),
            Block::Details {
                summary,
                open,
                body,
            } => self.details(ui, cx, summary, *open, body),
            Block::Group(body) => self.nodes(ui, cx, body, GAP),
            Block::Footnotes(body) => {
                let r = ui.allocate_space(vec2(ui.available_width(), 17.0)).1;
                ui.painter()
                    .hline(r.x_range(), r.center().y, Stroke::new(1.0, paint::edge(t)));
                let (size, fg) = (cx.size, cx.fg);
                cx.size = 13.0;
                cx.fg = color(t.fg_secondary);
                self.nodes(ui, cx, body, 8.0);
                (cx.size, cx.fg) = (size, fg);
            }
        }
        cx.center = was;
    }

    /// A glass card with a coloured bar along its left edge.
    fn panel(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        bar: [Color32; 2],
        f: impl FnOnce(&mut Self, &mut Ui, &mut Cx<'_>),
    ) {
        let back = ui.painter().add(Shape::Noop);
        let t = cx.theme;
        let r = inset(
            ui,
            Margin {
                left: 20,
                right: 16,
                top: 12,
                bottom: 12,
            },
            |ui| f(self, ui, cx),
        );
        let radius = CONTROL;
        let p = ui.painter();
        let line = Stroke::new(1.0, paint::edge(t));
        let shell = [
            paint::rounded(p, r, radius, fill(t, Glass::Card)),
            paint::ringed(p, r, radius, line),
        ];
        p.set(back, Shape::Vec(shell.into()));
        // Cut from the same rounded shape, so the bar follows the corner.
        let strip = Rect::from_min_size(r.min, vec2(4.0, r.height()));
        let p = ui.painter().with_clip_rect(strip.intersect(ui.clip_rect()));
        let whole = Rect::from_min_size(r.min, vec2(24.0_f32.min(r.width()), r.height()));
        paint::gradient(&p, whole, radius, bar, vec2(0.0, 1.0));
    }

    fn list(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, start: Option<u64>, items: &[Item]) {
        let tight = items
            .iter()
            .all(|i| i.body.len() <= 1 || !matches!(i.body[1].block, Block::Paragraph(_)));
        let digits = start.map_or(0, |s| {
            s.saturating_add(items.len() as u64).max(1).ilog10() + 1
        });
        let indent = if start.is_some() {
            16.0 + digits as f32 * 9.0
        } else {
            24.0
        };
        let was = std::mem::take(&mut cx.center);
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                ui.add_space(if tight { 5.0 } else { 12.0 });
            }
            let key = std::ptr::from_ref(item) as usize;
            self.cached(ui, cx, key, i, |s, ui, cx| {
                let top = ui.cursor().min;
                let mid = top.y + cx.size * 0.85;
                let t = cx.theme;
                let p = ui.painter();
                match (item.task, start) {
                    (Some(done), _) => {
                        let box_ =
                            Rect::from_center_size(pos2(top.x + 10.0, mid), Vec2::splat(15.0));
                        if done {
                            paint::accent(p, box_, 4.0, t, 0.0);
                            paint::icon(p, box_.center(), icons::CHECK, 11.0, color(t.gradient_fg));
                        } else {
                            let line = Stroke::new(1.5, color(t.fg_muted));
                            p.rect_stroke(box_.shrink(0.5), 4.0, line, egui::StrokeKind::Inside);
                        }
                    }
                    (None, Some(first)) => {
                        p.text(
                            pos2(top.x + indent - 8.0, mid),
                            egui::Align2::RIGHT_CENTER,
                            format!("{}.", first.saturating_add(i as u64)),
                            ui_font(cx.size),
                            color(t.fg_secondary),
                        );
                    }
                    (None, None) => {
                        p.circle_filled(pos2(top.x + 11.0, mid), 2.6, color(t.accent));
                    }
                }
                let m = Margin {
                    left: indent as i8,
                    ..Margin::ZERO
                };
                inset(ui, m, |ui| {
                    if item.body.is_empty() {
                        ui.add_space(cx.size * 1.7);
                    }
                    s.nodes(ui, cx, &item.body, if tight { 5.0 } else { 12.0 });
                });
            });
        }
        cx.center = was;
    }

    fn details(
        &mut self,
        ui: &mut Ui,
        cx: &mut Cx<'_>,
        summary: &[Inline],
        open: bool,
        body: &[Node],
    ) {
        let name = blocks::plain_text(summary);
        let is_open = *self.open.get(&name).unwrap_or(&open);
        let t = cx.theme;
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, is_open, &name));
        let c = if is_open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        paint::icon(
            ui.painter(),
            pos2(rect.left() + 8.0, rect.center().y),
            c,
            15.0,
            color(t.accent),
        );
        let (job, _) = job(cx, summary, 600.0, rect.width() - 24.0);
        let g = ui.painter().layout_job(job);
        let at = pos2(rect.left() + 22.0, rect.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, cx.fg);
        let toggled = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
        if toggled {
            self.open.insert(name, !is_open);
            self.known.fill(false);
            self.nested.clear();
            ui.ctx().request_repaint();
        }
        if is_open {
            ui.add_space(6.0);
            let m = Margin {
                left: 22,
                ..Margin::ZERO
            };
            inset(ui, m, |ui| self.nodes(ui, cx, body, 12.0));
        }
    }

    fn frontmatter(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, entries: &[Entry]) {
        // A name no summary can have, because white space is trimmed from those.
        const KEY: &str = " frontmatter";
        let is_open = self.open.get(KEY) == Some(&true);
        let t = cx.theme;
        let back = ui.painter().add(Shape::Noop);
        let r = inset(ui, Margin::symmetric(14, 9), |ui| {
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
            r.widget_info(|| {
                WidgetInfo::selected(Role::DisclosureTriangle, true, is_open, "Frontmatter")
            });
            let c = if is_open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            };
            let p = ui.painter();
            let mid = rect.center().y;
            paint::icon(p, pos2(rect.left() + 6.0, mid), c, 14.0, color(t.accent));
            let left = egui::Align2::LEFT_CENTER;
            p.text(
                pos2(rect.left() + 20.0, mid),
                left,
                "Frontmatter",
                ui_font(13.0),
                color(t.fg_primary),
            );
            let n = entries.len();
            let s = if n == 1 { "" } else { "s" };
            let right = egui::Align2::RIGHT_CENTER;
            p.text(
                pos2(rect.right(), mid),
                right,
                format!("{n} field{s}"),
                ui_font(12.0),
                color(t.fg_muted),
            );
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.open.insert(KEY.into(), !is_open);
                self.known.fill(false);
                ui.ctx().request_repaint();
            }
            if is_open {
                ui.add_space(8.0);
                egui::Grid::new("frontmatter")
                    .num_columns(2)
                    .spacing([20.0, 6.0])
                    .show(ui, |ui| {
                        for e in entries {
                            ui.label(style::rich(
                                e.key.as_str(),
                                13.0,
                                600.0,
                                color(t.fg_secondary),
                            ));
                            let font = if e.raw {
                                FontId::monospace(12.5)
                            } else {
                                ui_font(13.0)
                            };
                            let text = egui::RichText::new(&e.value)
                                .font(font)
                                .color(color(t.fg_primary));
                            ui.add(Label::new(text).wrap().selectable(true));
                            ui.end_row();
                        }
                    });
            }
        });
        let shape = egui::epaint::RectShape::new(
            r,
            8.0,
            fill(t, Glass::Card),
            Stroke::new(1.0, paint::edge(t)),
            egui::StrokeKind::Inside,
        );
        ui.painter().set(back, shape);
    }

    fn code(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, code: &Code) {
        let t = cx.theme;
        let area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 0.0));
        let back = ui.painter().add(Shape::Noop);
        let lines: Vec<&str> = code.text.split('\n').collect();
        let font = FontId::monospace(13.0);
        let row = 20.0;
        let id = ui.scope_id().with("code");
        let r = inset(ui, Margin::symmetric(16, 14), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("code")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        for (c, chunk) in lines.chunks(CODE_CHUNK).enumerate() {
                            let h = chunk.len() as f32 * row;
                            let at = ui.cursor().min;
                            if at.y > cx.clip.bottom() || at.y + h < cx.clip.top() {
                                ui.allocate_space(vec2(1.0, h));
                                continue;
                            }
                            let first = c * CODE_CHUNK;
                            let mut job = LayoutJob {
                                wrap: TextWrapping::no_max_width(),
                                ..LayoutJob::default()
                            };
                            for (i, line) in chunk.iter().enumerate() {
                                let spans = code.lines.as_ref().and_then(|l| l.get(first + i));
                                append_code(&mut job, line, spans, &font, row, t);
                                if i + 1 < chunk.len() {
                                    let f = TextFormat::simple(font.clone(), cx.fg);
                                    job.append(
                                        "\n",
                                        0.0,
                                        TextFormat {
                                            line_height: Some(row),
                                            ..f
                                        },
                                    );
                                }
                            }
                            selectable(ui, cx, job, &[]);
                        }
                    });
                });
        });
        let shape = egui::epaint::RectShape::new(
            r,
            10.0,
            if t.glass {
                color(t.bg_app).gamma_multiply(0.62)
            } else {
                color(t.bg_surface)
            },
            Stroke::new(1.0, paint::edge(t)),
            egui::StrokeKind::Inside,
        );
        ui.painter().set(back, shape);
        let corner =
            Rect::from_min_size(pos2(area.right() - 38.0, r.top() + 8.0), Vec2::splat(28.0));
        if ui.rect_contains_pointer(r) {
            let b = ui.interact(corner, id.with("copy"), Sense::click());
            b.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Copy code"));
            paint::card(ui.painter(), corner, 7.0, t, Glass::Menu);
            let copied: Option<f64> = ui.data(|d| d.get_temp(id));
            let fresh = copied.is_some_and(|at| ui.time() - at < 1.4);
            let icon = if fresh { icons::CHECK } else { icons::COPY };
            let tint = if fresh { t.success } else { t.fg_secondary };
            paint::icon(ui.painter(), corner.center(), icon, 14.0, color(tint));
            if fresh {
                ui.ctx().request_repaint_after_secs(1.4);
            }
            if b.on_hover_text("Copy code").clicked() {
                ui.copy_text(code.text.clone());
                let now = ui.time();
                ui.data_mut(|d| d.insert_temp(id, now));
            }
        } else if !code.language.is_empty() {
            ui.painter().text(
                pos2(r.right() - 14.0, r.top() + 10.0),
                egui::Align2::RIGHT_TOP,
                &code.language,
                ui_font(11.0),
                color(t.fg_muted),
            );
        }
    }

    fn table(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, align: &[blocks::Align], rows: &[Row]) {
        const PAD: Vec2 = vec2(13.0, 8.0);
        let n = align.len().max(1);
        let was = std::mem::take(&mut cx.center);
        let key = std::ptr::from_ref(rows) as *const () as usize;
        let avail = ui.available_width();
        let widths = match self.columns.get(&key) {
            Some((room, w)) if *room == avail => Arc::clone(w),
            _ => {
                let w = Arc::new(column_widths(ui, cx, n, rows, avail, PAD.x));
                self.columns.insert(key, (avail, Arc::clone(&w)));
                w
            }
        };
        let total: f32 = widths.iter().sum();
        let t = cx.theme;
        egui::ScrollArea::horizontal()
            .id_salt("table")
            .auto_shrink([true, true])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let origin = ui.cursor().min;
                    let back = ui.painter().add(Shape::Noop);
                    for (ri, r) in rows.iter().enumerate() {
                        let key = std::ptr::from_ref(r) as usize;
                        let at = ui.cursor().min;
                        if let Some(&h) = self.nested.get(&key)
                            && self.goto.is_none()
                            && (at.y > cx.clip.bottom() || at.y + h < cx.clip.top())
                        {
                            ui.allocate_space(vec2(total, h));
                            continue;
                        }
                        let tint = ui.painter().add(Shape::Noop);
                        let mut h = 0.0_f32;
                        let mut x = at.x;
                        for (ci, w) in widths.iter().enumerate() {
                            let cell = Rect::from_min_size(
                                pos2(x, at.y) + PAD,
                                vec2(w - PAD.x * 2.0, f32::INFINITY),
                            );
                            let mut c = ui.new_child(
                                UiBuilder::new()
                                    .id_salt((ri, ci))
                                    .max_rect(cell)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            c.spacing_mut().item_spacing = Vec2::ZERO;
                            if let Some(content) = r.cells.get(ci) {
                                cx.center = align.get(ci) == Some(&blocks::Align::Center);
                                let right = align.get(ci) == Some(&blocks::Align::Right);
                                let weight = if r.header { 650.0 } else { 400.0 };
                                let size = std::mem::replace(&mut cx.size, 14.0);
                                if right {
                                    let (mut job, links) = job(cx, content, weight, cell.width());
                                    job.halign = Align::Max;
                                    c.with_layout(Layout::top_down(Align::Max), |ui| {
                                        selectable(ui, cx, job, &links)
                                    });
                                } else {
                                    self.text(&mut c, cx, content, weight);
                                }
                                cx.size = size;
                            }
                            h = h.max(c.min_rect().height());
                            x += w;
                        }
                        let h = (h + PAD.y * 2.0).round();
                        let row = Rect::from_min_size(at, vec2(total, h));
                        ui.allocate_rect(row, Sense::hover());
                        self.nested.insert(key, h);
                        let f = if r.header {
                            paint::lift(t, 0.45)
                        } else if ri % 2 == 0 {
                            color(t.bg_hover).gamma_multiply(0.22)
                        } else {
                            Color32::TRANSPARENT
                        };
                        // The first and the last row fit into the corners of the table.
                        let top = if ri == 0 { CONTROL } else { 0.0 };
                        let foot = if ri + 1 == rows.len() { CONTROL } else { 0.0 };
                        let p = ui.painter();
                        let corners = [top, top, foot, foot];
                        p.set(tint, paint::rounded_each(p, row, corners, f));
                        if ri > 0 {
                            ui.painter().hline(
                                row.x_range(),
                                row.top(),
                                Stroke::new(1.0, paint::edge(t)),
                            );
                        }
                    }
                    let all = Rect::from_min_max(origin, pos2(origin.x + total, ui.cursor().top()));
                    let line = Stroke::new(1.0, paint::edge(t));
                    let mut x = origin.x;
                    for w in &widths[..n - 1] {
                        x += w;
                        ui.painter().vline(x, all.y_range(), line);
                    }
                    let p = ui.painter();
                    paint::ring(p, all, CONTROL, line);
                    let paper = fill(t, Glass::Card).gamma_multiply(0.5);
                    p.set(back, paint::rounded(p, all, CONTROL, paper));
                });
            });
        cx.center = was;
    }

    // ---- Text ----

    fn text(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, content: &[Inline], weight: f32) {
        if !content.iter().any(|i| matches!(i, Inline::Image { .. })) {
            let (mut job, links) = job(cx, content, weight, ui.available_width());
            if cx.center {
                job.halign = Align::Center;
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    selectable(ui, cx, job, &links)
                });
            } else {
                selectable(ui, cx, job, &links);
            }
            return;
        }
        // Pictures flow with the text. Each run of text or picture is one item; items go
        // in rows, and rows can be centred.
        let avail = ui.available_width();
        let mut items: Vec<(Vec2, Piece<'_>)> = Vec::new();
        let mut rest = content;
        while !rest.is_empty() {
            let n = rest
                .iter()
                .position(|i| matches!(i, Inline::Image { .. } | Inline::Break))
                .unwrap_or(rest.len());
            if n > 0 {
                let blank =
                    |i: &Inline| matches!(i, Inline::Text { text, .. } if text.trim().is_empty());
                if !rest[..n].iter().all(blank) {
                    let (job, links) = job(cx, &rest[..n], weight, avail);
                    let size = ui.fonts_mut(|f| f.layout_job(job.clone())).size();
                    items.push((size, Piece::Text(job, links)));
                }
                rest = &rest[n..];
                continue;
            }
            if let Inline::Image {
                src,
                alt,
                width,
                link,
            } = &rest[0]
            {
                let p = self.picture(ui, cx, src, alt, *width, avail);
                items.push((p.0, Piece::Picture(p.1, alt, link.as_deref(), src)));
            } else {
                items.push((vec2(f32::INFINITY, 0.0), Piece::Break));
            }
            rest = &rest[1..];
        }
        let mut i = 0;
        while i < items.len() {
            let (mut w, mut h, mut j) = (0.0_f32, 0.0_f32, i);
            while j < items.len() && (j == i || w + items[j].0.x <= avail) {
                if matches!(items[j].1, Piece::Break) {
                    break;
                }
                w += items[j].0.x + 6.0;
                h = h.max(items[j].0.y);
                j += 1;
            }
            let row = ui.allocate_space(vec2(avail, h)).1;
            let mut x = if cx.center {
                row.left() + ((avail - w + 6.0) / 2.0).max(0.0)
            } else {
                row.left()
            };
            for (k, (size, piece)) in items[i..j].iter().enumerate() {
                let r = Rect::from_min_size(pos2(x, row.top() + (h - size.y) / 2.0), *size);
                x += size.x + 6.0;
                self.piece(ui, cx, r, piece, i + k);
            }
            i = if j < items.len() && matches!(items[j].1, Piece::Break) {
                j + 1
            } else {
                j
            };
            if i < items.len() {
                ui.add_space(6.0);
            }
        }
    }

    fn piece(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, r: Rect, piece: &Piece<'_>, salt: usize) {
        match piece {
            Piece::Break => {}
            Piece::Text(job, links) => {
                let mut c = ui.new_child(
                    UiBuilder::new()
                        .id_salt(salt)
                        .max_rect(r.expand2(vec2(1.0, 0.0))),
                );
                selectable(&mut c, cx, job.clone(), links);
            }
            Piece::Picture(texture, alt, link, src) => {
                let id = ui.scope_id().with(("picture", salt));
                let sense = if link.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let resp = ui.interact(r, id, sense);
                let role = if link.is_some() {
                    Role::Link
                } else {
                    Role::Image
                };
                resp.widget_info(|| WidgetInfo::labeled(role, true, alt));
                match texture {
                    Some(t) => {
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().image(*t, r, uv, Color32::WHITE);
                    }
                    None => {
                        paint::card(ui.painter(), r, CONTROL, cx.theme, Glass::Card);
                        let text = chip_label(alt, src);
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            text,
                            ui_font(12.5),
                            color(cx.theme.fg_secondary),
                        );
                    }
                }
                if let Some(l) = link {
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(display_link(l));
                    if resp.clicked() {
                        self.follow(cx, l);
                    }
                } else if texture.is_none() {
                    resp.on_hover_text(if is_remote(src) {
                        "Pictures from the web are not loaded, for your privacy."
                    } else {
                        "This picture can't be shown."
                    });
                }
            }
        }
    }

    fn follow(&mut self, cx: &mut Cx<'_>, link: &str) {
        cx.out.link = Some(link.to_owned());
    }

    fn picture(
        &mut self,
        ui: &Ui,
        cx: &mut Cx<'_>,
        src: &str,
        alt: &str,
        width: Option<f32>,
        avail: f32,
    ) -> (Vec2, Option<egui::TextureId>) {
        let path = cx.folder.and_then(|f| local_path(src, f));
        if let Some(path) = path
            && let Picture::Ready(t) = cx.images.get(ui.ctx(), &path)
        {
            let natural = t.resolution_vec2();
            let w = width.unwrap_or(natural.x).min(avail).max(1.0);
            return (vec2(w, w * natural.y / natural.x.max(1.0)), Some(t.id()));
        }
        let g = ui
            .painter()
            .layout_no_wrap(chip_label(alt, src), ui_font(12.5), Color32::WHITE);
        (vec2((g.size().x + 20.0).min(avail), 28.0), None)
    }
}

enum Piece<'a> {
    Text(LayoutJob, Vec<Link>),
    Picture(Option<egui::TextureId>, &'a str, Option<&'a str>, &'a str),
    Break,
}

fn is_remote(src: &str) -> bool {
    src.contains("://") || src.starts_with("//")
}

fn chip_label(alt: &str, src: &str) -> String {
    let s = if alt.trim().is_empty() { src } else { alt };
    let mut s: String = s.chars().take(80).collect();
    if s.is_empty() {
        s.push_str("Image");
    }
    s
}

fn contains_anchor(n: &Node, anchor: &str) -> bool {
    n.anchors.iter().any(|a| a == anchor)
        || match &n.block {
            Block::Quote(b)
            | Block::Group(b)
            | Block::Footnotes(b)
            | Block::Alert { body: b, .. }
            | Block::Details { body: b, .. } => b.iter().any(|n| contains_anchor(n, anchor)),
            Block::List { items, .. } => items
                .iter()
                .any(|i| i.body.iter().any(|n| contains_anchor(n, anchor))),
            _ => false,
        }
}

/// A rough height for a block that has never been laid out.
fn estimate(n: &Node, width: f32) -> f32 {
    let text = |c: &[Inline], size: f32| {
        let chars: usize = c
            .iter()
            .map(|i| match i {
                Inline::Text { text, .. } => text.len(),
                Inline::Image { .. } => 60,
                _ => 0,
            })
            .sum();
        (chars as f32 * size * 0.5 / width.max(1.0)).ceil().max(1.0) * size * 1.7
    };
    let many = |b: &[Node]| b.iter().map(|n| estimate(n, width)).sum::<f32>();
    GAP + match &n.block {
        Block::Heading { level, content } => text(content, 32.0 - f32::from(*level) * 3.0),
        Block::Paragraph(c) => text(c, TEXT),
        Block::Code(c) => c.text.matches('\n').count() as f32 * 20.0 + 48.0,
        Block::Table { rows, .. } => rows.len() as f32 * 38.0,
        Block::List { items, .. } => items.iter().map(|i| many(&i.body) - GAP + 5.0).sum(),
        Block::Quote(b) | Block::Group(b) | Block::Footnotes(b) | Block::Alert { body: b, .. } => {
            many(b) + 20.0
        }
        Block::Details { .. } => 28.0,
        Block::Rule => 17.0,
    }
}

fn inset(ui: &mut Ui, m: Margin, f: impl FnOnce(&mut Ui)) -> Rect {
    let whole = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), f32::INFINITY));
    let inner = Rect::from_min_max(
        whole.min + vec2(m.leftf(), m.topf()),
        pos2(whole.right() - m.rightf(), f32::INFINITY),
    );
    let mut c = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    c.spacing_mut().item_spacing = Vec2::ZERO;
    c.set_width(inner.width());
    f(&mut c);
    let bottom = c.min_rect().bottom() + m.bottomf();
    let used = Rect::from_min_max(whole.min, pos2(whole.right(), bottom));
    ui.allocate_rect(used, Sense::hover());
    used
}

struct Link {
    chars: Range<usize>,
    href: Arc<str>,
    text: String,
}

fn job(cx: &Cx<'_>, content: &[Inline], weight: f32, width: f32) -> (LayoutJob, Vec<Link>) {
    let t = cx.theme;
    let mut job = LayoutJob {
        wrap: TextWrapping::wrap_at_width(width),
        ..LayoutJob::default()
    };
    let mut links: Vec<Link> = Vec::new();
    let mut chars = 0;
    let lh = (cx.size * 1.7).round();
    for i in content {
        match i {
            Inline::Text {
                text,
                style: s,
                link,
            } => {
                let small = s.small || s.raised || s.lowered;
                let size = if small { cx.size * 0.78 } else { cx.size };
                let mono = s.code || s.key;
                let font = if mono {
                    FontId::monospace(size * 0.89)
                } else {
                    ui_font(size)
                };
                let fg = if link.is_some() {
                    color(t.accent)
                } else {
                    cx.fg
                };
                let mut f = text_format(font, fg, false, s.italic);
                let w = if s.bold { 700.0 } else { weight };
                f.coords = egui::epaint::text::VariationCoords::new([("wght", w)]);
                // Shorter than the row, or there would be no room to move up or down.
                let shifted = s.raised || s.lowered;
                f.line_height = Some(if shifted { (lh * 0.72).round() } else { lh });
                f.valign = if s.raised {
                    Align::TOP
                } else if s.lowered {
                    Align::BOTTOM
                } else {
                    Align::Center
                };
                if mono {
                    f.background = paint::lift(t, if t.dark { 0.55 } else { 0.8 });
                    f.background_margin = Margin::symmetric(5, 0);
                    f.background_corner_radius = 4.into();
                    if s.key {
                        f.background_stroke = Stroke::new(1.0, paint::edge(t));
                    }
                }
                if s.mark {
                    f.background = color(t.warning).gamma_multiply(0.35);
                }
                if s.strike {
                    f.strikethrough = Stroke::new(1.0, fg);
                }
                if s.underline {
                    f.underline = Stroke::new(1.0, fg);
                }
                let n = text.chars().count();
                if let Some(href) = link {
                    match links.last_mut() {
                        Some(l) if l.chars.end == chars && l.href == *href => {
                            l.chars.end += n;
                            l.text.push_str(text);
                        }
                        _ => links.push(Link {
                            chars: chars..chars + n,
                            href: Arc::clone(href),
                            text: text.clone(),
                        }),
                    }
                }
                chars += n;
                job.append(text, 0.0, f);
            }
            Inline::Break => {
                let mut f = TextFormat::simple(ui_font(cx.size), cx.fg);
                f.line_height = Some(lh);
                job.append("\n", 0.0, f);
                chars += 1;
            }
            Inline::Check(on) => {
                let mut f = TextFormat::simple(ui_font(cx.size), color(t.accent));
                f.line_height = Some(lh);
                job.append(if *on { "[x] " } else { "[ ] " }, 0.0, f);
                chars += 4;
            }
            Inline::Image { alt, .. } => {
                let f = TextFormat::simple(ui_font(cx.size), cx.fg);
                job.append(alt, 0.0, f);
                chars += alt.chars().count();
            }
        }
    }
    (job, links)
}

fn append_code(
    job: &mut LayoutJob,
    line: &str,
    spans: Option<&nsp_core::highlight::LineSpans>,
    font: &FontId,
    row: f32,
    t: &Theme,
) {
    let mut push = |s: &str, st: nsp_core::highlight::Style| {
        let c = style::token_color(t, st.token);
        let mut f = text_format(font.clone(), c, st.bold, st.italic);
        f.line_height = Some(row);
        f.valign = Align::Center;
        job.append(s, 0.0, f);
    };
    let mut at = 0;
    for s in spans.map(|s| s.iter()).into_iter().flatten() {
        let end = (at + s.len as usize).min(line.len());
        push(&line[at..end], s.style);
        at = end;
    }
    if at < line.len() || line.is_empty() {
        push(&line[at..], Default::default());
    }
}

/// Paints text that can be selected, with working links.
fn selectable(ui: &mut Ui, cx: &mut Cx<'_>, job: LayoutJob, links: &[Link]) {
    let (pos, galley, resp) = Label::new(job).selectable(true).layout_in_ui(ui);
    let text = galley.text().to_owned();
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    LabelSelectionState::label_text_selection(
        ui,
        &resp,
        pos,
        Arc::clone(&galley),
        cx.fg,
        Stroke::NONE,
    );
    for (i, l) in links.iter().enumerate() {
        let rects = link_rects(&galley, &l.chars);
        // One target per row; the first one also stands for the link when tabbing.
        let mut hot = false;
        for (r, rect) in rects.iter().enumerate() {
            let rect = rect.translate(pos.to_vec2());
            let id = resp.id.with(("link", i, r));
            let lr = ui.interact(rect, id, Sense::click());
            lr.widget_info(|| WidgetInfo::labeled(Role::Link, true, &l.text));
            hot |= lr.hovered() || lr.has_focus();
            if lr.has_focus() {
                let ring = Stroke::new(1.0, color(cx.theme.accent));
                ui.painter()
                    .rect_stroke(rect.expand(2.0), 3.0, ring, egui::StrokeKind::Outside);
            }
            let lr = lr
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(display_link(&l.href));
            if lr.clicked() {
                cx.out.link = Some(l.href.to_string());
            }
        }
        if hot {
            for rect in rects {
                let rect = rect.translate(pos.to_vec2());
                let line = Stroke::new(1.0, color(cx.theme.accent));
                ui.painter()
                    .hline(rect.x_range(), rect.center().y + cx.size * 0.55, line);
            }
        }
    }
}

/// What to show about where a link goes. The real address, not the text of the link,
/// because the two differing is how people get tricked.
fn display_link(href: &str) -> String {
    let s = href
        .strip_prefix('#')
        .map_or(href, |a| a.strip_prefix(ID_PREFIX).unwrap_or(a));
    let mut out: String = s.chars().take(200).collect();
    if out.len() < s.len() {
        out.push('…');
    }
    out
}

fn link_rects(g: &Galley, chars: &Range<usize>) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut at = 0;
    for row in &g.rows {
        let n = row.glyphs.len();
        let from = chars.start.max(at);
        let to = chars.end.min(at + n);
        if from < to {
            let a = row.glyphs[from - at].pos.x;
            // The space at which a row breaks belongs to the row, but not to the link.
            let shown = &row.glyphs[from - at..to - at];
            let last = shown.iter().rfind(|g| g.chr != ' ').unwrap_or(&shown[0]);
            let b = last.max_x();
            let r = row.rect();
            out.push(Rect::from_x_y_ranges(
                row.pos.x + a..=row.pos.x + b,
                r.y_range(),
            ));
        }
        at += n + usize::from(row.ends_with_newline);
    }
    out
}

/// Shares the width out: columns that fit keep their natural width, the rest divide what
/// is left in proportion. The last element records the width this was made for.
fn column_widths(
    ui: &Ui,
    cx: &mut Cx<'_>,
    n: usize,
    rows: &[Row],
    avail: f32,
    pad: f32,
) -> Vec<f32> {
    let size = std::mem::replace(&mut cx.size, 14.0);
    let mut want = vec![40.0_f32; n];
    // Measuring every row of an enormous table isn't worth it; a sample gives good widths.
    for r in rows.iter().take(200) {
        for (w, c) in want.iter_mut().zip(&r.cells) {
            let weight = if r.header { 650.0 } else { 400.0 };
            let (job, _) = job(cx, c, weight, f32::INFINITY);
            let natural = ui.fonts_mut(|f| f.layout_job(job)).size().x;
            *w = w.max(natural + pad * 2.0 + 2.0);
        }
    }
    cx.size = size;
    let mut out = want.clone();
    if want.iter().sum::<f32>() > avail {
        let mut open: Vec<usize> = (0..n).collect();
        let mut left = avail;
        while !open.is_empty() {
            let share = left / open.len() as f32;
            let fits: Vec<usize> = open.iter().copied().filter(|&i| want[i] <= share).collect();
            if fits.is_empty() {
                let total: f32 = open.iter().map(|&i| want[i].sqrt()).sum();
                for &i in &open {
                    out[i] = (left * want[i].sqrt() / total).max(90.0);
                }
                break;
            }
            for i in fits {
                left -= want[i];
                open.retain(|&o| o != i);
            }
        }
    }
    out
}
