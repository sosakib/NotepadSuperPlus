//! The start page, shown while nothing is open.

use crate::app::NspApp;
use crate::doc::file_name;
use crate::filetype;
use crate::header::full_uv;
use crate::icons;
use crate::paint::{self, Glass};
use crate::style::{self, color, step};
use crate::widgets::{Kind, Row, button_of, button_width, caption, elided, keys_at, line_at};
use eframe::egui::{self, Align2, Color32, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use nsp_core::commands::CommandId;

/// How tall the buttons are on this page, where they are what one comes for.
const HERO: f32 = 42.0;

impl NspApp {
    pub fn welcome(&mut self, back: &Ui, ui: &mut Ui, page: Rect, pad: [f32; 2]) {
        let t = self.theme;
        let radius = if t.liquid { step::SHEET } else { 0.0 };
        let fill = paint::fill(t, Glass::Preview).gamma_multiply(0.7);
        back.painter().rect_filled(page, radius, fill);
        let r = Rect::from_min_max(page.min + vec2(0.0, pad[0]), page.max - vec2(0.0, pad[1]));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("welcome").max_rect(r));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut ui, |ui| {
            let w = (r.width() - 48.0).min(720.0);
            let mut h = 540.0;
            if w < 560.0 {
                h += 200.0;
            }
            ui.add_space(((r.height() - h) / 2.0).max(20.0));
            ui.vertical_centered(|ui| {
                ui.set_width(w);
                if let Some(l) = &self.logo {
                    let (_, at) = ui.allocate_space(Vec2::splat(88.0));
                    paint::halo(ui.painter(), at.shrink(8.0), 20.0, t, 0.35);
                    ui.painter().image(l.id(), at, full_uv(), Color32::WHITE);
                }
                ui.add_space(18.0);
                let (_, at) = ui.allocate_space(vec2(w, 44.0));
                let slogan = style::rich("Focus. Read. Write. Organize.", step::DISPLAY.min(w / 16.0), 750.0, Color32::WHITE);
                if t.liquid {
                    // One bright thing on the page is enough: the button for a new document.
                    let fg = color(t.fg_primary);
                    let g = ui.painter().layout_job(slogan);
                    let at = at.center() - g.size() / 2.0;
                    ui.painter().galley_with_override_text_color(at, g, fg);
                } else {
                    let p = ui.painter();
                    paint::gradient_text(p, at.center(), Align2::CENTER_CENTER, slogan, t);
                }
                ui.add_space(6.0);
                let sub = "A fast, light home for Markdown, notes and code. Everything stays on this computer.";
                let mut job = style::rich(sub, step::LEAD, 400.0, color(t.fg_secondary));
                job.halign = egui::Align::Center;
                ui.label(job);
                ui.add_space(22.0);
                let buttons = [
                    (icons::PLUS, "New document", Kind::Primary, CommandId::NewFile),
                    (icons::FILE, "Open file", Kind::Glass, CommandId::OpenFile),
                    (icons::FOLDER_OPEN, "Open folder", Kind::Glass, CommandId::OpenFolder),
                    (icons::COMMAND, "Commands", Kind::Glass, CommandId::TogglePalette),
                ];
                let width: f32 = buttons
                    .iter()
                    .map(|b| button_width(ui.painter(), Some(b.0), b.1, HERO) + 10.0)
                    .sum::<f32>()
                    - 10.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    ui.add_space(((w - width) / 2.0).max(0.0));
                    for (c, name, kind, id) in buttons {
                        if button_of(ui, t, Some(c), name, kind, HERO).clicked() {
                            self.run(id);
                        }
                    }
                });
                ui.add_space(30.0);
                let wide = w >= 560.0;
                let cw = if wide { (w - 16.0) / 2.0 } else { w };
                let (_, at) = ui.allocate_space(vec2(w, if wide { 216.0 } else { 440.0 }));
                let a = Rect::from_min_size(at.min, vec2(cw, 212.0));
                let b = if wide { a.translate(vec2(cw + 16.0, 0.0)) } else { a.translate(vec2(0.0, 224.0)) };
                self.welcome_recent(ui, a);
                self.welcome_keys(ui, b);
            });
            ui.add_space(20.0);
        });
    }

    fn welcome_recent(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        paint::card(ui.painter(), r, step::CARD, t, Glass::Card);
        caption(
            ui.painter(),
            t,
            r.left() + 18.0,
            r.top() + 22.0,
            "Recent files",
        );
        let mut ui = ui.new_child(
            UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 0.0)).with_min_y(r.top() + 38.0)),
        );
        ui.spacing_mut().item_spacing.y = 1.0;
        if self.recent.files.is_empty() {
            let at = r.center() + vec2(0.0, 8.0);
            let mut job = style::rich(
                "Files you open or save show up here.",
                13.0,
                400.0,
                color(t.fg_muted),
            );
            job.wrap.max_width = r.width() - 40.0;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(at - g.size() / 2.0, g, Color32::WHITE);
            return;
        }
        let list: Vec<_> = self.recent.files.iter().take(5).cloned().collect();
        for path in list {
            if self.recent_row(&mut ui, &path) {
                self.open(path, None);
            }
        }
    }

    pub fn recent_row(&self, ui: &mut Ui, path: &std::path::Path) -> bool {
        let t = self.theme;
        let name = file_name(path);
        let folder = path.parent().map(file_name).unwrap_or_default();
        let on = self
            .current()
            .is_some_and(|d| d.path.as_deref() == Some(path));
        let row = Row {
            height: 32.0,
            ..Row::new(&name).icon(' ').note(&folder).on(on)
        };
        let r = row.show(ui, t);
        filetype::paint(
            ui.painter(),
            pos2(r.rect.left() + 18.0, r.rect.center().y),
            18.0,
            &name,
        );
        r.on_hover_text(path.display().to_string()).clicked()
    }

    fn welcome_keys(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let p = ui.painter();
        paint::card(p, r, step::CARD, t, Glass::Card);
        caption(p, t, r.left() + 18.0, r.top() + 22.0, "Keyboard shortcuts");
        let mut y = r.top() + 54.0;
        for id in [
            CommandId::GoToFile,
            CommandId::TogglePalette,
            CommandId::ShowSearch,
            CommandId::ToggleSidebar,
            CommandId::Find,
        ] {
            let info = id.info();
            let g = elided(
                p,
                info.title,
                13.0,
                450.0,
                color(t.fg_primary),
                r.width() - 150.0,
            );
            line_at(p, r.left() + 18.0, y, g);
            if let Some(c) = info.chord {
                keys_at(p, t, r.right() - 16.0, y, c);
            }
            y += 32.0;
        }
    }
}
