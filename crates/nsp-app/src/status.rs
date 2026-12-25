//! The status bar with its menus, and the message that appears above it.

use crate::app::NspApp;
use crate::icons;
use crate::motion;
use crate::paint::{self, Glass};
use crate::style::{self, color, step, ui_font};
use crate::widgets::{self, Row, elided, focus_ring, line_at, menu};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Popup, Rect, RectAlign, Role, Sense, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use nsp_core::commands::CommandId;
use nsp_core::text_codec::{LineEnding, TextEncoding};

impl NspApp {
    pub fn status_bar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        ui.interact(r, Id::unique("status bar"), Sense::click_and_drag());
        let p = ui.painter().clone();
        let y = r.center().y;
        // Without panels around it, the text keeps clear of the window's round corners.
        let edge = if t.liquid { 12.0 } else { 18.0 };
        let mut right = r.right() - edge + 2.0;
        let wide = r.width() > 900.0;
        let item = |ui: &Ui, right: &mut f32, name: &str, text: &str, c: Color32, click: bool| {
            let g = p.layout_no_wrap(text.to_owned(), ui_font(step::SMALL), c);
            let b = Rect::from_min_size(
                pos2(*right - g.size().x - 10.0, r.top() + 3.0),
                vec2(g.size().x + 10.0, r.height() - 6.0),
            );
            *right = b.left() - 5.0;
            let sense = if click {
                Sense::click()
            } else {
                Sense::hover()
            };
            let resp = ui.interact(b, Id::unique(("status", name)), sense);
            resp.widget_info(|| {
                WidgetInfo::labeled(
                    if click { Role::Button } else { Role::Label },
                    true,
                    format!("{name}: {text}"),
                )
            });
            if click && resp.hovered() {
                paint::round(&p, b, step::CHIP, paint::lift(t, 0.7));
            }
            line_at(&p, b.left() + 5.0, y, g);
            if click {
                focus_ring(ui, &resp, b, step::CHIP, t);
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            }
        };
        let bar = |right: &mut f32| {
            p.vline(*right, y - 6.0..=y + 6.0, Stroke::new(1.0, paint::edge(t)));
            *right -= 6.0;
        };
        let (fg, muted) = (color(t.fg_secondary), color(t.fg_muted));
        let b = item(ui, &mut right, "Theme", t.name, fg, true);
        self.theme_menu(&b, RectAlign::TOP_END);
        bar(&mut right);
        if self.config.zoom != 0 {
            let z = format!("{}%", 100 + self.config.zoom * 10);
            if item(ui, &mut right, "Zoom", &z, fg, true)
                .on_hover_text("Reset zoom")
                .clicked()
            {
                self.run(CommandId::ZoomReset);
            }
        }
        if let Some(d) = self.current() {
            let (line, col) = d.buf.line_col(d.buf.primary().head);
            let place = format!("Ln {}, Col {}", line + 1, col + 1);
            let (eol, encoding) = (d.eol, d.encoding);
            let chosen = d
                .buf
                .selections()
                .iter()
                .map(|s| s.end() - s.start())
                .sum::<usize>();
            let stats = d.stats;
            if item(ui, &mut right, "Position", &place, fg, true)
                .on_hover_text("Go to line")
                .clicked()
            {
                self.run(CommandId::GoToLine);
            }
            let b = item(ui, &mut right, "Line endings", eol.label(), muted, true);
            self.eol_menu(&b);
            let b = item(ui, &mut right, "Encoding", encoding.label(), muted, true);
            self.encoding_menu(&b);
            let lang = self.language();
            item(ui, &mut right, "Language", lang, fg, false);
            if let Some(s) = stats {
                let mut text = format!("{} words · {} chars", grouped(s.words), grouped(s.chars));
                if wide {
                    text += &format!(" · ~{} min read", s.reading_minutes().max(1));
                }
                if chosen > 0 {
                    text = format!("{} selected · {text}", grouped(chosen));
                }
                let g = p.layout_no_wrap(text, ui_font(step::SMALL), muted);
                let room = right - r.left() - 40.0 - g.size().x;
                if room > 60.0 {
                    let s = elided(&p, &self.status, step::SMALL, 400.0, fg, room.min(460.0));
                    let x = r.left() + edge + s.size().x + 18.0;
                    line_at(&p, r.left() + edge, y, s);
                    line_at(&p, x, y, g);
                    self.speak(ui, r);
                    return;
                }
            }
        }
        let room = right - r.left() - 24.0;
        line_at(
            &p,
            r.left() + edge,
            y,
            elided(&p, &self.status, step::SMALL, 400.0, fg, room),
        );
        self.speak(ui, r);
    }

    /// Lets screen readers announce the message.
    fn speak(&self, ui: &Ui, r: Rect) {
        let at = Rect::from_min_size(r.min, vec2(12.0, r.height()));
        let resp = ui.interact(at, Id::unique("message"), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(Role::Status, true, &self.status));
        ui.ctx()
            .accesskit_node_builder(resp.id, |n| n.set_live(egui::accesskit::Live::Polite));
    }

    fn eol_menu(&mut self, anchor: &egui::Response) {
        let t = self.theme;
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let popup = Popup::menu(anchor).align(RectAlign::TOP_END).width(200.0);
        let r = menu(popup, t, |ui| {
            let mut picked = None;
            for (e, note) in [
                (LineEnding::Lf, "Linux, macOS"),
                (LineEnding::CrLf, "Windows"),
                (LineEnding::Cr, "Old Mac"),
            ] {
                if Row::new(e.label())
                    .note(note)
                    .on(d.eol == e)
                    .show(ui, t)
                    .clicked()
                {
                    picked = Some(e);
                }
            }
            picked
        });
        if let Some(e) = r.flatten().filter(|e| *e != d.eol && !d.lossy) {
            if d.eol == LineEnding::Mixed {
                let text = d.buf.rope().to_string();
                d.buf
                    .replace_all(&text.replace("\r\n", "\n").replace('\r', "\n"));
            }
            d.eol = e;
            d.buf.mark_unsaved();
        }
    }

    fn encoding_menu(&mut self, anchor: &egui::Response) {
        let t = self.theme;
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let popup = Popup::menu(anchor).align(RectAlign::TOP_END).width(200.0);
        let r = menu(popup, t, |ui| {
            let mut picked = None;
            let mut list = vec![
                TextEncoding::Utf8,
                TextEncoding::Utf8Bom,
                TextEncoding::Utf16Le,
                TextEncoding::Utf16Be,
            ];
            if !list.contains(&d.encoding) {
                list.push(d.encoding);
            }
            for e in list {
                if Row::new(e.label())
                    .on(d.encoding == e)
                    .show(ui, t)
                    .clicked()
                {
                    picked = Some(e);
                }
            }
            picked
        });
        if let Some(e) = r.flatten().filter(|e| *e != d.encoding && !d.lossy) {
            d.encoding = e;
            d.buf.mark_unsaved();
            self.status = format!("Will be saved as {}", e.label());
        }
    }

    pub fn toast(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let Some(toast) = &self.toast else { return };
        let area = egui::Area::new(Id::unique("toast"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(r.right_bottom() - vec2(18.0, 16.0));
        let mut gone = false;
        area.show(ui.ctx(), |ui| {
            motion::glide_in(ui, vec2(0.0, 10.0));
            widgets::on_glass(ui, t, Glass::Float, step::CARD, 12, |ui| {
                ui.horizontal(|ui| {
                    let c = if toast.error {
                        (icons::CIRCLE_ALERT, t.danger)
                    } else {
                        (icons::INFO, t.accent)
                    };
                    let (_, at) = ui.allocate_space(Vec2::splat(20.0));
                    paint::icon(ui.painter(), at.center(), c.0, 17.0, color(c.1));
                    ui.scope(|ui| {
                        ui.set_max_width(340.0);
                        ui.label(style::rich(
                            toast.text.as_str(),
                            13.0,
                            450.0,
                            color(t.fg_primary),
                        ));
                    });
                    gone = widgets::icon_button(ui, t, icons::X, "Dismiss", false, 24.0).clicked();
                });
            });
        });
        if gone {
            self.toast = None;
        }
    }
}

pub fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
