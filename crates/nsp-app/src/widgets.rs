//! The controls every part of the window is built from.

use crate::motion;
use crate::paint::{self, Glass};
use crate::style::{self, color, step, ui_font};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Galley, Id, Margin, Painter, Popup, Rect,
    Response, Role, Sense, Shape, Stroke, TextEdit, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob,
    vec2,
};
use nsp_core::commands::Chord;
use nsp_core::theme::Theme;
use std::sync::Arc;

pub const MAC: bool = cfg!(target_os = "macos");

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one thing most people come to a view for. At most one in each.
    Primary,
    /// Everything else: clear glass that lets the strong one lead.
    Glass,
    /// Throws something away.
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
        paint::ring(ui.painter(), rect.expand(3.0), radius + 3.0, s);
    }
}

/// A button with a word on it. Everything one presses is a pill or a circle, everything one
/// reads stands on a rounded rectangle, so the two can be told apart without colour.
pub fn button(ui: &mut Ui, t: &Theme, icon: Option<char>, text: &str, kind: Kind) -> Response {
    button_of(ui, t, icon, text, kind, step::PRESS)
}

/// The width [`button_of`] will take.
pub fn button_width(p: &Painter, icon: Option<char>, text: &str, height: f32) -> f32 {
    let g = p.layout_job(style::rich(text, step::BODY, 580.0, Color32::PLACEHOLDER));
    // An icon carries less weight than a letter, so its side needs a little less room.
    let sides = if icon.is_some() {
        height * 0.94 + 24.0
    } else {
        height
    };
    (g.size().x + sides).ceil()
}

/// The same in another height.
pub fn button_of(
    ui: &mut Ui,
    t: &Theme,
    icon: Option<char>,
    text: &str,
    kind: Kind,
    height: f32,
) -> Response {
    let enabled = ui.is_enabled();
    let strong = kind == Kind::Primary && enabled;
    let fg = match kind {
        _ if !enabled => color(t.fg_muted),
        Kind::Primary => paint::on_solid(t),
        Kind::Glass => color(t.fg_primary),
        Kind::Danger => color(t.danger),
    };
    let size = vec2(button_width(ui.painter(), icon, text, height), height);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    let down = r.is_pointer_button_down_on();
    let hot = ui.ctx().animate_bool(r.id, r.hovered() && !down);
    // Comes a little closer when it is pointed at, and gives way under the finger.
    let press = ui.ctx().animate_bool(r.id.with("press"), down);
    let body = rect
        .shrink2(vec2(1.6, 1.0) * press)
        .translate(vec2(0.0, -hot));
    let round = body.height() / 2.0;
    let p = ui.painter();
    if strong {
        paint::halo(p, body, round, t, 0.35 + hot * 0.25);
        if t.liquid {
            paint::float_shadow(p, body, round, t, 0.42 + hot * 0.16);
        }
        paint::solid(p, body, round, t, hot);
        paint::glow(p, body, round, t, if t.liquid { 0.0 } else { hot });
    } else {
        paint::control(p, body, round, t, hot);
    }
    let g = p.layout_job(style::rich(text, step::BODY, 580.0, fg));
    let mut x = body.center().x - g.size().x / 2.0;
    if let Some(c) = icon {
        x += 11.0;
        paint::icon(p, pos2(x - 16.0, body.center().y), c, 16.0, fg);
    }
    line_at(p, x, body.center().y, g);
    focus_ring(ui, &r, body, round, t);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A round button showing only an icon. `label` is its tooltip and spoken name.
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
    let press = ui
        .ctx()
        .animate_bool(id.with("press"), r.is_pointer_button_down_on());
    let p = ui.painter();
    let body = rect.shrink(rect.width() * 0.03 * press);
    let round = body.height() / 2.0;
    if on {
        paint::round(p, body, round, paint::lift(t, 0.8));
    }
    paint::round(p, body, round, paint::lift(t, hot * 0.7 + press * 0.3));
    let fg = if on {
        color(t.accent)
    } else {
        style::mix(t.fg_secondary, t.fg_primary, hot)
    };
    paint::icon(p, body.center(), c, (rect.height() * 0.58).min(18.0), fg);
    focus_ring(ui, &r, rect, rect.height() / 2.0, t);
    r.on_hover_text(label)
}

/// A name tag beside something that shows only an icon. It is there at once, because in a row
/// of icons one looks for a name and does not want to wait for it. Where the name can already be
/// read, the tag only adds the shortcut, so it `waits`.
pub fn tip_beside(
    ui: &Ui,
    r: &Response,
    t: &Theme,
    label: &str,
    chord: Option<Chord>,
    waits: bool,
) {
    let ctx = ui.ctx();
    let id = r.id.with("tip");
    let wanted = r.hovered() || r.has_focus();
    let k = if waits {
        let calm = motion::calm(ctx);
        let since = ctx.animate_bool_with_time(id, wanted, if calm { 0.0 } else { 0.7 });
        ((since - 0.78) / 0.22).clamp(0.0, 1.0)
    } else {
        motion::toward(ctx, id, wanted, motion::QUICK)
    };
    if k <= 0.0 {
        return;
    }
    let mut p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, id));
    p.set_opacity(k);
    let deep = paint::rail(t).deep;
    let fg = color(if t.dark { t.fg_primary } else { t.bg_app });
    let name = p.layout_job(style::rich(label, step::BODY, 550.0, fg));
    let keys = chord.map(|c| {
        let faint = fg.gamma_multiply(0.72);
        p.layout_no_wrap(
            c.parts(MAC).join(if MAC { "" } else { "+" }),
            ui_font(step::SMALL),
            faint,
        )
    });
    let w = name.size().x + keys.as_ref().map_or(0.0, |g| g.size().x + 12.0) + 24.0;
    let at = pos2(
        r.rect.right() + 12.0 - 6.0 * (1.0 - k),
        r.rect.center().y - 15.0,
    );
    let tag = Rect::from_min_size(at, vec2(w, 30.0));
    paint::float_shadow(&p, tag, step::CONTROL, t, 0.5);
    paint::round(&p, tag, step::CONTROL, deep);
    if t.dark {
        paint::rim(&p, tag, step::CONTROL, t, 0.8);
    }
    let x = tag.left() + 12.0;
    let used = line_at(&p, x, tag.center().y, name);
    if let Some(g) = keys {
        line_at(&p, x + used + 12.0, tag.center().y, g);
    }
}

pub fn icon_button(ui: &mut Ui, t: &Theme, c: char, label: &str, on: bool, size: f32) -> Response {
    let (id, rect) = ui.allocate_space(Vec2::splat(size));
    icon_at(ui, t, rect, id.with(label), c, label, on)
}

/// Paints a shortcut as key caps, ending at `right`. Returns the width used. `radius` is that of
/// the cap, which depends on what it lies in.
pub fn keys_at(p: &Painter, t: &Theme, right: f32, y: f32, chord: Chord, radius: f32) -> f32 {
    let mut x = right;
    for part in chord.parts(MAC).iter().rev() {
        let g = p.layout_no_wrap(part.clone(), ui_font(step::TINY), color(t.fg_secondary));
        let w = (g.size().x + 12.0).max(22.0);
        let cap = Rect::from_min_size(pos2(x - w, y - 10.0), vec2(w, 20.0));
        paint::round(p, cap, radius, paint::lift(t, 0.55));
        paint::ring(p, cap, radius, Stroke::new(1.0, paint::edge(t)));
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
    let to = f32::from(u8::from(*on));
    let (k, speed) = motion::spring(ui.ctx(), r.id, to * 18.0, motion::LENS, true);
    let k = k / 18.0;
    let hot = ui.ctx().animate_bool(r.id.with("hot"), r.hovered());
    let p = ui.painter();
    let line = Stroke::new(1.0, color(t.border_strong));
    paint::round(p, rect, 11.0, paint::lift(t, 0.8 + 0.4 * hot));
    paint::ring(p, rect, 11.0, line);
    paint::lens(p, rect, 11.0, t, k.clamp(0.0, 1.0), 0.0);
    // The knob stretches on its way, like a drop between two places.
    let long = 15.0 + (speed.abs() / 26.0).min(7.0);
    let knob = pos2(
        egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, k),
        rect.center().y,
    );
    let knob = Rect::from_center_size(knob, vec2(long, 15.0));
    let knob = knob.translate(vec2(
        (rect.left() + 3.5 - knob.left()).max(0.0) + (rect.right() - 3.5 - knob.right()).min(0.0),
        0.0,
    ));
    let ink = color(t.fg_secondary).lerp_to_gamma(paint::lens_colors(t).ink, k.clamp(0.0, 1.0));
    paint::round(p, knob, 7.5, ink);
    focus_ring(ui, &r, rect, 11.0, t);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A one line text field on glass. `width` includes its margins.
pub fn field(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    text: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    field_with(ui, t, id, text, hint, width, 0.0)
}

/// The same with some room kept free at its end.
pub fn field_with(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    text: &mut String,
    hint: &str,
    width: f32,
    tail: f32,
) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let line = if focused {
        color(t.accent)
    } else if t.liquid {
        paint::edge(t)
    } else {
        color(t.border_strong)
    };
    let fill = match (t.liquid, t.dark) {
        (true, true) => Color32::from_white_alpha(18),
        (true, false) => Color32::from_white_alpha(170),
        _ => color(t.bg_app).gamma_multiply(if t.glass { 0.6 } else { 1.0 }),
    };
    let frame = Frame::new().inner_margin(Margin {
        left: 14,
        right: 14 + tail as i8,
        top: 8,
        bottom: 8,
    });
    let below = ui.painter().add(Shape::Noop);
    let r = TextEdit::singleline(text)
        .id(id)
        .hint_text(egui::RichText::new(hint).color(color(t.fg_muted)))
        .font(ui_font(step::BODY))
        .text_color(color(t.fg_primary))
        .frame(frame)
        .desired_width(width)
        .show(ui)
        .response
        .response;
    let p = ui.painter();
    let round = r.rect.height() / 2.0;
    let line = Stroke::new(if focused { 1.5 } else { 1.0 }, line);
    let shell = [
        paint::rounded(p, r.rect, round, fill),
        paint::ringed(p, r.rect, round, line),
    ];
    p.set(below, Shape::Vec(shell.into()));
    r.widget_info(|| {
        let mut i = WidgetInfo::text_edit(true, "", text.as_str(), hint);
        i.label = Some(hint.trim_end_matches('…').to_owned());
        i
    });
    r
}

/// Puts glass under whatever `f` adds. It gets its size from the content, so its place in
/// the painting order is kept free until that is known.
pub fn on_glass<R>(
    ui: &mut Ui,
    t: &Theme,
    g: Glass,
    radius: f32,
    margin: impl Into<Margin>,
    f: impl FnOnce(&mut Ui) -> R,
) -> R {
    let below = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(margin).show(ui, f);
    let pane = paint::pane(ui.painter(), r.response.rect, radius, t, g);
    ui.painter().set(below, pane);
    r.inner
}

/// The light behind the row one points at. It slides from row to row instead of jumping, so the
/// eye keeps hold of it. Its place in the painting order is below the rows, which are only
/// known after it was made.
pub struct Glide {
    slot: egui::layers::ShapeIdx,
    id: Id,
}

impl Glide {
    pub fn new(ui: &Ui, id: Id) -> Self {
        Self {
            slot: ui.painter().add(Shape::Noop),
            id,
        }
    }

    /// Paints it at `to`, or lets it fade where it was.
    pub fn finish(self, ui: &Ui, t: &Theme, to: Option<(Rect, Rect)>, radius: f32, strength: f32) {
        let ctx = ui.ctx();
        let k = motion::toward(ctx, self.id.with("shown"), to.is_some(), motion::QUICK);
        let kept = self.id.with("last");
        let Some((to, clip)) = to.or_else(|| ctx.data(|d| d.get_temp(kept))) else {
            return;
        };
        ctx.data_mut(|d| d.insert_temp(kept, (to, clip)));
        let seen = k > 0.05;
        let r = motion::slide(ctx, self.id.with("at"), to, motion::ROW, seen);
        let p = ui.painter().with_clip_rect(clip);
        p.set(
            self.slot,
            paint::rounded(&p, r, radius, paint::lift(t, strength * k)),
        );
    }
}

/// Where the row of a menu that wants the light says so, in the frame that is being drawn.
fn wanted() -> Id {
    Id::unique("row that wants the light")
}

/// Shows a menu that glides away from what was clicked.
pub fn menu<R>(popup: Popup<'_>, t: &Theme, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let side = popup.get_best_align();
    let beside = side.parent.x() != side.child.x() && side.parent.y() == side.child.y();
    let from = match (beside, side.child.x(), side.child.y()) {
        (true, Align::Min, _) => vec2(-6.0, 0.0),
        (true, ..) => vec2(6.0, 0.0),
        (_, _, Align::Max) => vec2(0.0, 6.0),
        _ => vec2(0.0, -6.0),
    };
    let r = popup.frame(Frame::NONE).show(|ui| {
        motion::glide_in(ui, from);
        on_glass(ui, t, Glass::Menu, step::CARD, 6, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let glide = Glide::new(ui, ui.layer_id().id.with("glide"));
            let key = wanted();
            let none: Option<(Rect, Rect)> = None;
            ui.data_mut(|d| d.insert_temp(key, none));
            let r = f(ui);
            let to = ui.data_mut(|d| d.remove_temp::<Option<(Rect, Rect)>>(key));
            glide.finish(ui, t, to.flatten(), step::CONTROL, 0.6);
            r
        })
    });
    r.map(|r| r.inner)
}

/// A dialog in the middle of the window. Returns true when it was dismissed.
pub fn modal(
    ctx: &egui::Context,
    t: &Theme,
    name: &str,
    width: f32,
    f: impl FnOnce(&mut Ui),
) -> bool {
    dialog(ctx, t, name, width, None, f)
}

/// The same with its top edge at a height, for one whose size changes while it is open.
pub fn dialog(
    ctx: &egui::Context,
    t: &Theme,
    name: &str,
    width: f32,
    top: Option<f32>,
    f: impl FnOnce(&mut Ui),
) -> bool {
    let id = Id::unique(("modal", name));
    let max = ctx.content_rect().shrink(24.0);
    let rise = 10.0 * (1.0 - motion::arrival(ctx, id.with("arrival"), motion::MENU));
    let (anchor, y) = match top {
        Some(y) => (Align2::CENTER_TOP, y + rise),
        None => (Align2::CENTER_CENTER, rise),
    };
    // Real glass shows what is behind the dialog, so less of it has to be dimmed.
    let real = paint::stage(ctx).engine.is_some() && t.glass;
    let dim = match (t.dark, real) {
        (true, true) => 0.45,
        (true, false) => 0.62,
        (false, true) => 0.34,
        (false, false) => 0.45,
    };
    let r = egui::Modal::new(id)
        .area(egui::Modal::default_area(id).anchor(anchor, vec2(0.0, y)))
        .frame(Frame::NONE)
        .backdrop_color(color(t.bg_app).gamma_multiply(dim))
        .show(ctx, |ui| {
            on_glass(ui, t, Glass::Dialog, step::SHEET, 0, |ui| {
                ui.set_width(width.min(max.width()));
                ui.set_max_height(max.height());
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.response()
                    .widget_info(|| WidgetInfo::labeled(Role::Dialog, true, name));
                f(ui);
            });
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
            height: step::LINE,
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
        if self.on {
            paint::round(p, rect, step::CONTROL, paint::lift(t, 0.85));
        } else if r.hovered() || r.has_focus() {
            // In a menu one light serves all rows. Elsewhere each row has its own.
            let key = wanted();
            let shared = ui.data_mut(|d| {
                let slot = d.get_temp::<Option<(Rect, Rect)>>(key);
                if slot.is_some() {
                    d.insert_temp(key, Some((rect, ui.clip_rect())));
                }
                slot.is_some()
            });
            if !shared {
                paint::round(p, rect, step::CONTROL, paint::lift(t, 0.6));
            }
        }
        let y = rect.center().y;
        let mut x = rect.left() + 10.0;
        if let Some(c) = self.icon {
            paint::icon(p, pos2(x + 8.0, y), c, 15.0, color(t.fg_secondary));
            x += 26.0;
        }
        let mut right = rect.right() - 8.0;
        if let Some(c) = self.chord {
            right -= keys_at(p, t, right, y, c, step::CHIP) + 8.0;
        }
        if let Some(n) = self.note {
            let g = elided(p, n, step::SMALL, 400.0, color(t.fg_muted), right - x);
            right -= g.size().x;
            line_at(p, right, y, g);
            right -= 10.0;
        }
        line_at(
            p,
            x,
            y,
            elided(
                p,
                self.text,
                step::BODY,
                450.0,
                color(t.fg_primary),
                right - x,
            ),
        );
        r
    }
}

/// A small heading over a list or a group.
pub fn caption(p: &Painter, t: &Theme, x: f32, y: f32, text: &str) {
    let g = p.layout_job(style::rich(text, step::SMALL, 600.0, color(t.fg_secondary)));
    line_at(p, x, y, g);
}
