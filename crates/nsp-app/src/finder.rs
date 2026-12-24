//! The card for finding and replacing inside the document.

use crate::app::NspApp;
use crate::icons;
use crate::motion;
use crate::paint::{self, Glass};
use crate::style::{color, step, ui_font};
use crate::widgets::{self, Kind};
use eframe::egui::{self, Align2, Id, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};

/// The room for the number of matches inside the field.
const TALLY: f32 = 60.0;

impl NspApp {
    pub fn finder_card(&mut self, ui: &mut Ui, pane: Rect) {
        let t = self.theme;
        // In a narrow pane it reaches over the edge a little, so the field stays usable.
        let w = (pane.width() - 28.0).clamp(400.0, 448.0);
        let h = if self.finder.replace { 88.0 } else { 48.0 };
        let x = (pane.right() - w - 18.0).max(pane.left() + 8.0);
        let card = Rect::from_min_size(pos2(x, pane.top() + 10.0), vec2(w, h));
        // What the buttons and the gaps between them leave over.
        let field_width = w - 16.0 - 24.0 - 6.0 * 26.0 - 7.0 * 3.0;
        // Swallows clicks, so they don't reach the text below.
        ui.interact(card, Id::unique("finder"), Sense::click_and_drag());
        let k = motion::arrival(ui.ctx(), Id::unique("finder arrives"), motion::MENU);
        let card = card.translate(vec2(0.0, -8.0 * (1.0 - k)));
        let mut p = ui.painter().clone();
        p.multiply_opacity(k);
        p.add(paint::pane(&p, card, step::CARD, t, Glass::Float));
        let inner = card.shrink2(vec2(8.0, 7.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("find").max_rect(inner));
        ui.multiply_opacity(k);
        ui.spacing_mut().item_spacing = vec2(3.0, 6.0);
        let (mut step, mut close) = (0, false);
        ui.horizontal(|ui| {
            let c = if self.finder.replace {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            };
            if widgets::icon_button(ui, t, c, "Toggle replace", false, 24.0).clicked() {
                self.finder.replace = !self.finder.replace;
            }
            let id = Id::unique("find text");
            let before = self.finder.query.clone();
            let text = &mut self.finder.query;
            let field = widgets::field_with(ui, t, id, text, "Find", field_width, TALLY);
            if widgets::take_focus(&field, &mut self.finder.focus) {
                select_all(ui, id, &self.finder.query);
            }
            if self.finder.query != before {
                step = 2;
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                step = if ui.input(|i| i.modifiers.shift) {
                    -1
                } else {
                    1
                };
                field.request_focus();
            }
            let f = &self.finder;
            let count = match (&f.error, f.query.is_empty(), f.matches.len(), f.current) {
                (Some(_), ..) => "Invalid".to_owned(),
                (_, true, ..) => String::new(),
                (_, _, 0, _) => "No results".to_owned(),
                (_, _, n, Some(i)) => format!("{} of {n}", i + 1),
                (_, _, n, None) => format!("{n} found"),
            };
            let bad = f.error.is_some() || (f.matches.is_empty() && !f.query.is_empty());
            // The tally stands at the end of the field, inside it.
            let at = field.rect.with_min_x(field.rect.right() - TALLY - 8.0);
            let resp = ui.interact(at, Id::unique("tally"), Sense::hover());
            let fg = color(if bad { t.danger } else { t.fg_muted });
            ui.painter().text(
                pos2(at.right() - 13.0, at.center().y),
                Align2::RIGHT_CENTER,
                &count,
                ui_font(step::SMALL),
                fg,
            );
            resp.widget_info(|| WidgetInfo::labeled(Role::Status, true, &count));
            if let Some(e) = &f.error {
                resp.on_hover_text(e);
            }
            let o = &mut self.finder.opts;
            for (on, c, name) in [
                (&mut o.case_sensitive, icons::CASE_SENSITIVE, "Match case"),
                (&mut o.whole_word, icons::WHOLE_WORD, "Whole word"),
                (&mut o.regex, icons::REGEX, "Use regular expression"),
            ] {
                if widgets::icon_button(ui, t, c, name, *on, 26.0).clicked() {
                    *on = !*on;
                }
            }
            if widgets::icon_button(ui, t, icons::ARROW_UP, "Previous match", false, 26.0).clicked()
            {
                step = -1;
            }
            if widgets::icon_button(ui, t, icons::ARROW_DOWN, "Next match", false, 26.0).clicked() {
                step = 1;
            }
            close = widgets::icon_button(ui, t, icons::X, "Close find", false, 26.0).clicked();
        });
        if self.finder.replace {
            ui.horizontal(|ui| {
                ui.add_space(27.0);
                let id = Id::unique("replace text");
                let text = &mut self.finder.with;
                let r = widgets::field(ui, t, id, text, "Replace with", field_width);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.replace(false);
                    r.request_focus();
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                for (all, name) in [(false, "Replace"), (true, "All")] {
                    if widgets::button_of(ui, t, None, name, Kind::Glass, 30.0).clicked() {
                        self.replace(all);
                    }
                }
            });
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) || close {
            self.finder.open = false;
            self.focus_editor = true;
            ui.ctx().request_repaint();
            return;
        }
        match step {
            2 => {
                // Typing jumps to the first match at or after the start of the selection.
                if let Some(d) = self.docs.get_mut(self.active) {
                    let at = d.buf.primary().start();
                    d.buf.select_one(nsp_core::buffer::Selection::caret(at));
                }
                self.find_step(false);
            }
            0 => {}
            s => self.find_step(s < 0),
        }
    }
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    s.cursor
        .set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
    s.store(ui.ctx(), id);
}
