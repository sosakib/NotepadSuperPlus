//! The controls every part of the window is built from.

use crate::paint::{self, Glass};
use crate::style::{self, color, ui_font};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Frame, Galley, Id, Margin, Painter, Rect, Response,
    Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};
use nsp_core::commands::Chord;
use nsp_core::theme::Theme;
use std::sync::Arc;

pub const MAC: bool = cfg!(target_os = "macos");

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

/// Text on one line, cut with an ellipsis when it doesn't fit.
pub fn elided(
    p: &Painter,
    text: &str,
    size: f32,
    weight: f32,
    c: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = style::rich(text, size, weight, c);
    one_line(&mut job, width);
    p.layout_job(job)
}

pub fn one_line(job: &mut LayoutJob, width: f32) {
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
}

/// Paints one line, vertically centred, and returns its width.
pub fn line_at(p: &Painter, x: f32, y: f32, g: Arc<Galley>) -> f32 {
    let w = g.size().x;
    p.galley(pos2(x, y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    w
}

/// Moves the keyboard to `r` and says when it has arrived. A dialog that has just closed
/// holds the focus back for a frame, so this asks until it worked.
pub fn take_focus(r: &Response, wanted: &mut bool) -> bool {
    if !*wanted {
        return false;
    }
    *wanted = !r.has_focus();
    if *wanted {
        r.request_focus();
        r.ctx.request_repaint();
    }
    !*wanted
}

pub fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32, t: &Theme) {
    if r.has_focus() {
        let s = Stroke::new(2.0, color(t.accent));
        ui.painter()
            .rect_stroke(rect.expand(1.0), radius + 1.0, s, StrokeKind::Outside);
    }
}

pub fn button(ui: &mut Ui, t: &Theme, icon: Option<char>, text: &str, kind: Kind) -> Response {
    let fg = match kind {
        Kind::Primary => t.gradient_fg,
        Kind::Secondary => t.accent,
        Kind::Ghost => t.fg_primary,
        Kind::Danger => t.danger,
    };
    let fg = if ui.is_enabled() {
        color(fg)
    } else {
        color(t.fg_muted)
    };
    let g = ui.painter().layout_job(style::rich(text, 13.5, 600.0, fg));
    let lead = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(g.size().x + lead + 28.0, 34.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let hot = ui
        .ctx()
        .animate_bool(r.id, r.hovered() && !r.is_pointer_button_down_on());
    let p = ui.painter();
    if kind == Kind::Primary && ui.is_enabled() {
        paint::halo(p, rect, 9.0, t, 0.35 + hot * 0.25);
        paint::accent(p, rect, 9.0, t, hot * 0.10);
    } else {
        paint::card(p, rect, 9.0, t, Glass::Card);
        p.rect_filled(rect, 9.0, color(t.bg_active).gamma_multiply(hot * 0.6));
    }
    if let Some(c) = icon {
        paint::icon(p, pos2(rect.left() + 22.0, rect.center().y), c, 15.0, fg);
    }
    line_at(p, rect.left() + 14.0 + lead, rect.center().y, g);
    focus_ring(ui, &r, rect, 9.0, t);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A square button showing only an icon. `label` is its tooltip and spoken name.
pub fn icon_at(ui: &Ui, t: &Theme, rect: Rect, id: Id, c: char, label: &str, on: bool) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| {
        if on {
            WidgetInfo::selected(Role::Button, true, true, label)
        } else {
            WidgetInfo::labeled(Role::Button, true, label)
        }
    });
    let hot = ui.ctx().animate_bool(id, r.hovered());
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 7.0, color(t.bg_active).gamma_multiply(0.7));
    }
    p.rect_filled(rect, 7.0, color(t.bg_active).gamma_multiply(hot * 0.6));
    let fg = if on {
        color(t.accent)
    } else {
        style::mix(t.fg_secondary, t.fg_primary, hot)
    };
    paint::icon(p, rect.center(), c, (rect.height() * 0.58).min(18.0), fg);
    focus_ring(ui, &r, rect, 7.0, t);
    r.on_hover_text(label)
}

pub fn icon_button(ui: &mut Ui, t: &Theme, c: char, label: &str, on: bool, size: f32) -> Response {
    let (id, rect) = ui.allocate_space(Vec2::splat(size));
    icon_at(ui, t, rect, id.with(label), c, label, on)
}

/// Paints a shortcut as key caps, ending at `right`. Returns the width used.
pub fn keys_at(p: &Painter, t: &Theme, right: f32, y: f32, chord: Chord) -> f32 {
    let mut x = right;
    for part in chord.parts(MAC).iter().rev() {
        let g = p.layout_no_wrap(part.clone(), ui_font(11.0), color(t.fg_secondary));
        let w = (g.size().x + 12.0).max(22.0);
        let cap = Rect::from_min_size(pos2(x - w, y - 10.0), vec2(w, 20.0));
        p.rect(
            cap,
            5.0,
            color(t.bg_active).gamma_multiply(0.55),
            Stroke::new(1.0, paint::edge(t)),
            StrokeKind::Inside,
        );
        p.galley(cap.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        x -= w + 4.0;
    }
    right - x
}

pub fn toggle(ui: &mut Ui, t: &Theme, on: &mut bool, label: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, label));
    let k = ui.ctx().animate_bool(r.id, *on);
    let p = ui.painter();
    p.rect(
        rect,
        11.0,
        color(t.bg_active).gamma_multiply(0.8),
        Stroke::new(1.0, color(t.border_strong)),
        StrokeKind::Inside,
    );
    if k > 0.0 {
        let c = paint::accent_colors(t).map(|c| c.gamma_multiply(k));
        paint::gradient(p, rect, 11.0, c, vec2(1.0, 0.3));
    }
    let knob = pos2(
        egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, k),
        rect.center().y,
    );
    let knob_color = style::mix(t.fg_secondary, t.gradient_fg, k);
    p.circle_filled(knob, 7.5, knob_color);
    focus_ring(ui, &r, rect, 11.0, t);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A one line text field on glass.
pub fn field(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    text: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let line = if focused {
        color(t.accent)
    } else {
        color(t.border_strong)
    };
    let frame = Frame::new()
        .fill(color(t.bg_app).gamma_multiply(if t.glass { 0.6 } else { 1.0 }))
        .stroke(Stroke::new(1.0, line))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 6));
    let r = TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(color(t.fg_muted)))
        .font(ui_font(13.5))
        .text_color(color(t.fg_primary))
        .frame(frame)
        .desired_width(width)
        .show(ui)
        .response
        .response;
    r.widget_info(|| {
        let mut i = WidgetInfo::text_edit(true, "", text.as_str(), hint);
        i.label = Some(hint.trim_end_matches('…').to_owned());
        i
    });
    r
}

pub fn popup_frame(t: &Theme) -> Frame {
    Frame::new()
        .fill(paint::fill(t, Glass::Popup))
        .stroke(Stroke::new(1.0, paint::edge(t)))
        .corner_radius(12)
        .inner_margin(6)
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(if t.dark { 130 } else { 45 }),
        })
}

/// A dialog in the middle of the window. Returns true when it was dismissed.
pub fn modal(
    ctx: &egui::Context,
    t: &Theme,
    name: &str,
    width: f32,
    f: impl FnOnce(&mut Ui),
) -> bool {
    let max = ctx.content_rect().shrink(24.0);
    let r = egui::Modal::new(Id::unique(("modal", name)))
        .frame(popup_frame(t).corner_radius(16).inner_margin(0))
        .backdrop_color(color(t.bg_app).gamma_multiply(if t.dark { 0.62 } else { 0.45 }))
        .show(ctx, |ui| {
            ui.set_width(width.min(max.width()));
            ui.set_max_height(max.height());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.response()
                .widget_info(|| WidgetInfo::labeled(Role::Dialog, true, name));
            f(ui);
        });
    r.should_close()
}

/// A row in a menu or list, with an icon in front and a shortcut behind.
pub struct Row<'a> {
    pub icon: Option<char>,
    pub text: &'a str,
    pub note: Option<&'a str>,
    pub chord: Option<Chord>,
    pub on: bool,
    pub height: f32,
}

impl<'a> Row<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            icon: None,
            text,
            note: None,
            chord: None,
            on: false,
            height: 30.0,
        }
    }

    pub fn icon(mut self, c: char) -> Self {
        self.icon = Some(c);
        self
    }

    pub fn note(mut self, s: &'a str) -> Self {
        self.note = Some(s);
        self
    }

    pub fn chord(mut self, c: Option<Chord>) -> Self {
        self.chord = c;
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn show(self, ui: &mut Ui, t: &Theme) -> Response {
        let size = vec2(ui.available_width(), self.height);
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::MenuItem, true, self.on, self.text));
        let p = ui.painter();
        if r.hovered() || r.has_focus() || self.on {
            let k = if self.on { 0.85 } else { 0.6 };
            p.rect_filled(rect, 7.0, color(t.bg_active).gamma_multiply(k));
        }
        let y = rect.center().y;
        let mut x = rect.left() + 10.0;
        if let Some(c) = self.icon {
            paint::icon(p, pos2(x + 8.0, y), c, 15.0, color(t.fg_secondary));
            x += 26.0;
        }
        let mut right = rect.right() - 8.0;
        if let Some(c) = self.chord {
            right -= keys_at(p, t, right, y, c) + 8.0;
        }
        if let Some(n) = self.note {
            let g = elided(p, n, 11.5, 400.0, color(t.fg_muted), right - x);
            right -= g.size().x;
            line_at(p, right, y, g);
            right -= 10.0;
        }
        line_at(
            p,
            x,
            y,
            elided(p, self.text, 13.0, 450.0, color(t.fg_primary), right - x),
        );
        r
    }
}

/// A small heading in capitals, as over the panels.
pub fn caption(p: &Painter, t: &Theme, x: f32, y: f32, text: &str) {
    let f = FontId {
        size: 11.5,
        ..ui_font(11.5)
    };
    p.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        text.to_uppercase(),
        f,
        color(t.fg_secondary),
    );
}
