//! Everything that opens in the middle of the window.

use crate::app::{FileOp, Format, NAME, NspApp, Pick};
use crate::chrome::full_uv;
use crate::doc::file_name;
use crate::icons;
use crate::paint::{self, Glass};
use crate::style::{self, color, ui_font};
use crate::widgets::{
    self, Kind, button, caption, elided, field, focus_ring, keys_at, line_at, modal, toggle,
};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Key, Margin, Modifiers, Rect, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use nsp_core::commands::{COMMANDS, Command, CommandId};
use nsp_core::fsops;
use nsp_core::fuzzy::fuzzy_match;
use nsp_core::text_codec::TextEncoding;
use nsp_core::theme::{SYSTEM, THEMES, Theme};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Palette {
    query: String,
    at: usize,
    fresh: bool,
    started: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SettingsTab {
    Appearance,
    Editor,
    Shortcuts,
    About,
}

pub enum Dialog {
    Palette(Palette),
    Settings(SettingsTab),
    Export(Format),
    GoTo(String),
    /// Closing a document with unsaved changes.
    Close(u64),
    Quit,
    /// The text has characters its encoding can't hold.
    Encoding(u64, String),
    Trash(PathBuf),
}

impl NspApp {
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let keep = match &mut d {
            Dialog::Palette(p) => self.palette(ctx, p),
            Dialog::Settings(tab) => self.settings(ctx, tab),
            Dialog::Export(f) => self.export(ctx, f),
            Dialog::GoTo(text) => self.go_to_dialog(ctx, text),
            Dialog::Close(id) => self.close_dialog(ctx, *id),
            Dialog::Quit => self.quit_dialog(ctx),
            Dialog::Encoding(id, why) => self.encoding_dialog(ctx, *id, why),
            Dialog::Trash(p) => self.trash_dialog(ctx, p),
        };
        // An action may have opened the next dialog already.
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        } else if self.dialog.is_none() {
            // A command from the palette may have sent the keyboard elsewhere.
            self.focus_editor =
                !self.finder.focus && !(self.side.visible && self.side.search.focus);
        }
    }

    fn palette(&mut self, ctx: &egui::Context, p: &mut Palette) -> bool {
        let t = self.theme;
        let mut run = None;
        let q = p.query.trim().to_owned();
        let mut found: Vec<(&Command, f32)> = COMMANDS
            .iter()
            .filter(|c| c.id != CommandId::TogglePalette)
            .filter_map(|c| {
                if q.is_empty() {
                    return Some((c, 0.0));
                }
                fuzzy_match(&q, &format!("{} {}", c.title, c.category)).map(|m| (c, m.score))
            })
            .collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        p.at = p.at.min(found.len().saturating_sub(1));
        let mut moved = false;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                p.at = (p.at + 1).min(found.len().saturating_sub(1));
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                p.at = p.at.saturating_sub(1);
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                run = found.get(p.at).map(|c| c.0.id);
            }
        });
        let max = ctx.content_rect();
        let area = egui::Modal::default_area(Id::unique("palette")).anchor(
            egui::Align2::CENTER_TOP,
            vec2(0.0, (max.height() * 0.12).min(110.0)),
        );
        let r = egui::Modal::new(Id::unique("palette"))
            .area(area)
            .frame(widgets::popup_frame(t).corner_radius(16).inner_margin(0))
            .backdrop_color(color(t.bg_app).gamma_multiply(if t.dark { 0.5 } else { 0.35 }))
            .show(ctx, |ui| {
                ui.set_width(560.0_f32.min(max.width() - 40.0));
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (_, top) = ui.allocate_space(vec2(ui.available_width(), 52.0));
                paint::icon(
                    ui.painter(),
                    pos2(top.left() + 26.0, top.center().y),
                    icons::SEARCH,
                    17.0,
                    color(t.accent),
                );
                let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
                    top.min + vec2(46.0, 13.0),
                    top.max - vec2(14.0, 0.0),
                )));
                let before = p.query.clone();
                let f = egui::TextEdit::singleline(&mut p.query)
                    .id(Id::unique("command"))
                    .hint_text(egui::RichText::new("Type a command…").color(color(t.fg_muted)))
                    .font(ui_font(16.0))
                    .text_color(color(t.fg_primary))
                    .frame(egui::Frame::new().inner_margin(Margin::symmetric(0, 3)))
                    .desired_width(f32::INFINITY)
                    .show(&mut c)
                    .response
                    .response;
                if !p.started {
                    p.started = true;
                    f.request_focus();
                }
                p.fresh = before != p.query;
                if p.fresh {
                    p.at = 0;
                }
                ui.painter().hline(
                    top.x_range(),
                    top.bottom(),
                    Stroke::new(1.0, paint::edge(t)),
                );
                egui::Frame::new().inner_margin(6).show(ui, |ui| {
                    if found.is_empty() {
                        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 60.0));
                        let g = elided(
                            ui.painter(),
                            "No matching commands",
                            13.0,
                            400.0,
                            color(t.fg_muted),
                            r.width(),
                        );
                        ui.painter()
                            .galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                    }
                    ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for (i, (c, _)) in found.iter().enumerate() {
                            let on = i == p.at;
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36.0),
                                Sense::click(),
                            );
                            resp.widget_info(|| {
                                WidgetInfo::selected(Role::ListBoxOption, true, on, c.title)
                            });
                            let pt = ui.painter();
                            if on {
                                pt.rect_filled(r, 9.0, color(t.bg_active).gamma_multiply(0.85));
                                let bar =
                                    Rect::from_min_size(r.min + vec2(0.0, 9.0), vec2(3.0, 18.0));
                                paint::gradient(
                                    pt,
                                    bar,
                                    1.5,
                                    paint::accent_colors(t),
                                    vec2(0.0, 1.0),
                                );
                                if moved {
                                    resp.scroll_to_me(None);
                                }
                            }
                            let y = r.center().y;
                            let mut right = r.right() - 10.0;
                            if let Some(k) = c.chord {
                                right -= keys_at(pt, t, right, y, k);
                            }
                            let g = elided(pt, c.category, 11.5, 400.0, color(t.fg_muted), 90.0);
                            line_at(pt, r.left() + 14.0, y, g);
                            let x = r.left() + 100.0;
                            line_at(
                                pt,
                                x,
                                y,
                                elided(
                                    pt,
                                    c.title,
                                    13.5,
                                    500.0,
                                    color(t.fg_primary),
                                    right - x - 8.0,
                                ),
                            );
                            if resp.hovered() && ui.input(|i| i.pointer.is_moving()) {
                                p.at = i;
                            }
                            if resp.clicked() {
                                run = Some(c.id);
                            }
                        }
                    });
                });
            });
        if let Some(id) = run {
            self.run(id);
            return false;
        }
        !r.should_close()
    }

    // ---- Preferences ----

    fn settings(&mut self, ctx: &egui::Context, tab: &mut SettingsTab) -> bool {
        let t = self.theme;
        let mut close = false;
        let h = (ctx.content_rect().height() - 60.0).min(560.0);
        let gone = modal(ctx, t, "Preferences", 780.0, |ui| {
            close = self.dialog_head(ui, "Preferences", "Settings are saved automatically");
            let w = ui.available_width();
            let (_, r) = ui.allocate_space(vec2(w, h - 64.0));
            let nav = Rect::from_min_size(r.min, vec2(170.0, r.height()));
            ui.painter()
                .vline(nav.right(), nav.y_range(), Stroke::new(1.0, paint::edge(t)));
            let mut y = nav.top() + 12.0;
            for (id, c, name) in [
                (SettingsTab::Appearance, icons::PALETTE, "Appearance"),
                (SettingsTab::Editor, icons::TYPE, "Editor"),
                (SettingsTab::Shortcuts, icons::KEYBOARD, "Shortcuts"),
                (SettingsTab::About, icons::INFO, "About"),
            ] {
                let b = Rect::from_min_size(pos2(nav.left() + 10.0, y), vec2(150.0, 36.0));
                y += 40.0;
                let on = *tab == id;
                let resp = ui.interact(b, Id::unique(("settings", name)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, name));
                let p = ui.painter();
                let fg = if on {
                    paint::accent(p, b, 9.0, t, 0.0);
                    color(t.gradient_fg)
                } else {
                    if resp.hovered() {
                        p.rect_filled(b, 9.0, color(t.bg_active).gamma_multiply(0.5));
                    }
                    color(t.fg_secondary)
                };
                paint::icon(p, pos2(b.left() + 20.0, b.center().y), c, 16.0, fg);
                line_at(
                    p,
                    b.left() + 38.0,
                    b.center().y,
                    elided(p, name, 13.5, if on { 650.0 } else { 500.0 }, fg, 110.0),
                );
                focus_ring(ui, &resp, b, 9.0, t);
                if resp.clicked() {
                    *tab = id;
                }
            }
            let body = Rect::from_min_max(
                pos2(nav.right() + 22.0, r.top() + 4.0),
                r.max - vec2(8.0, 8.0),
            );
            let mut c = ui.new_child(UiBuilder::new().id_salt(*tab as u8).max_rect(body));
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(&mut c, |ui| {
                    ui.set_width(body.width() - 16.0);
                    ui.add_space(12.0);
                    match tab {
                        SettingsTab::Appearance => self.appearance(ui),
                        SettingsTab::Editor => self.editor_settings(ui),
                        SettingsTab::Shortcuts => shortcuts(ui, t),
                        SettingsTab::About => self.about(ui),
                    }
                    ui.add_space(12.0);
                });
        });
        !(gone || close)
    }

    fn dialog_head(&self, ui: &mut Ui, title: &str, sub: &str) -> bool {
        let t = self.theme;
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 64.0));
        let p = ui.painter();
        line_at(
            p,
            r.left() + 22.0,
            r.top() + 25.0,
            elided(p, title, 17.0, 680.0, color(t.fg_primary), r.width() - 90.0),
        );
        line_at(
            p,
            r.left() + 22.0,
            r.top() + 45.0,
            elided(p, sub, 12.0, 400.0, color(t.fg_muted), r.width() - 90.0),
        );
        p.hline(r.x_range(), r.bottom(), Stroke::new(1.0, paint::edge(t)));
        let b = Rect::from_center_size(pos2(r.right() - 30.0, r.center().y), Vec2::splat(30.0));
        widgets::icon_at(
            ui,
            t,
            b,
            Id::unique(("close", title)),
            icons::X,
            "Close",
            false,
        )
        .clicked()
    }

    fn appearance(&mut self, ui: &mut Ui) {
        let t = self.theme;
        heading(
            ui,
            t,
            "Theme",
            "Applies to the whole window, the editor and the preview together.",
        );
        let system = self.config.theme == SYSTEM;
        let mut on = system;
        setting(
            ui,
            t,
            "Match the system",
            "Miami Sunset when the system is dark, Daybreak when it is light.",
            |ui| {
                toggle(ui, t, &mut on, "Match the system");
            },
        );
        if on != system {
            self.config.theme = if on { SYSTEM.into() } else { t.id.into() };
        }
        for (glass, dark, name) in [
            (true, true, "Glass, dark"),
            (true, false, "Glass, light"),
            (false, true, "Classic"),
        ] {
            ui.add_space(14.0);
            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 22.0));
            caption(ui.painter(), t, r.left(), r.center().y, name);
            let list: Vec<&Theme> = THEMES
                .iter()
                .filter(|x| x.glass == glass && (!glass || x.dark == dark))
                .collect();
            let n = 3;
            let w = (ui.available_width() - 12.0 * (n as f32 - 1.0)) / n as f32;
            for row in list.chunks(n) {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for x in row {
                        if theme_card(ui, t, x, !on && x.id == t.id, w) {
                            self.config.theme = x.id.into();
                        }
                    }
                });
            }
        }
    }

    fn editor_settings(&mut self, ui: &mut Ui) {
        let t = self.theme;
        heading(
            ui,
            t,
            "Editor",
            "Typography and behaviour of the source pane.",
        );
        setting(
            ui,
            t,
            "Soft word wrap",
            "Wrap long lines to the width of the editor.",
            |ui| {
                toggle(ui, t, &mut self.config.word_wrap, "Soft word wrap");
            },
        );
        let fonts = self.fonts.clone();
        let mut font = self.config.font_family.clone();
        setting(
            ui,
            t,
            "Font family",
            "Fixed width fonts found on this computer.",
            |ui| {
                choice(ui, t, "Font family", &mut font, &fonts, |f| f.clone());
            },
        );
        if font != self.config.font_family {
            self.config.font_family = font;
            self.load_font();
        }
        setting(
            ui,
            t,
            "Font size",
            "Size of the text in the editor.",
            |ui| {
                let sizes = [12, 13, 14, 15, 16, 18, 20, 24];
                choice(
                    ui,
                    t,
                    "Font size",
                    &mut self.config.font_size,
                    &sizes,
                    |s| format!("{s} px{}", if *s == 14 { " (default)" } else { "" }),
                );
            },
        );
        setting(
            ui,
            t,
            "Crash recovery",
            "Keep a private copy of unsaved text on this computer.",
            |ui| {
                toggle(ui, t, &mut self.config.crash_recovery, "Crash recovery");
            },
        );
        setting(
            ui,
            t,
            "Hidden files",
            "Show files whose name starts with a dot in the explorer.",
            |ui| {
                toggle(
                    ui,
                    t,
                    &mut self.config.show_hidden_files,
                    "Show hidden files",
                );
            },
        );
    }

    fn about(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            if let Some(l) = &self.logo {
                let (_, at) = ui.allocate_space(Vec2::splat(84.0));
                paint::halo(ui.painter(), at.shrink(8.0), 20.0, t, 0.35);
                ui.painter().image(l.id(), at, full_uv(), Color32::WHITE);
            }
            ui.add_space(14.0);
            ui.label(style::rich(NAME, 20.0, 700.0, color(t.fg_primary)));
            ui.add_space(4.0);
            let v = concat!("Version ", env!("CARGO_PKG_VERSION"));
            ui.label(style::rich(v, 12.5, 450.0, color(t.accent)));
            ui.add_space(12.0);
            let mut job = style::rich(
                "A free, open source editor for Markdown, notes and code. No accounts and no telemetry. Everything stays on this computer.",
                13.5,
                400.0,
                color(t.fg_secondary),
            );
            job.wrap.max_width = 400.0;
            job.halign = egui::Align::Center;
            ui.label(job);
        });
        ui.add_space(18.0);
        let system = match std::env::consts::OS {
            "macos" => "macOS",
            "windows" => "Windows",
            "linux" => "Linux",
            o => o,
        };
        for (k, v) in [
            ("License", "MIT".to_owned()),
            ("Built with", "Rust, egui".to_owned()),
            (
                "Running on",
                format!("{system} ({})", std::env::consts::ARCH),
            ),
        ] {
            setting(ui, t, k, "", |ui| {
                ui.label(style::rich(v, 13.0, 500.0, color(t.fg_primary)));
            });
        }
        setting(
            ui,
            t,
            "Settings folder",
            "Your settings, session and recovery copies.",
            |ui| {
                if button(ui, t, None, "Copy path", Kind::Ghost).clicked() {
                    ui.copy_text(self.data_dir.display().to_string());
                    self.status = "Path copied".into();
                }
            },
        );
    }

    // ---- Smaller dialogs ----

    fn export(&mut self, ctx: &egui::Context, format: &mut Format) -> bool {
        let t = self.theme;
        let Some(d) = self.current() else {
            return false;
        };
        let (id, title) = (d.id, d.title.clone());
        let (mut close, mut go) = (false, false);
        let gone = modal(ctx, t, "Export document", 460.0, |ui| {
            close = self.dialog_head(ui, "Export document", &title);
            pad(ui, |ui| {
                for (f, c, name, about) in [
                    (
                        Format::Html,
                        icons::GLOBE,
                        "Web page (.html)",
                        "Rendered and styled, in a single file",
                    ),
                    (
                        Format::Markdown,
                        icons::CODE,
                        "Markdown (.md)",
                        "The source as it is",
                    ),
                    (
                        Format::Text,
                        icons::FILE_TEXT,
                        "Plain text (.txt)",
                        "The source for any text editor",
                    ),
                ] {
                    let on = *format == f;
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
                    let p = ui.painter();
                    paint::card(p, r, 11.0, t, Glass::Card);
                    if on {
                        let s = Stroke::new(1.5, color(t.accent));
                        p.rect_stroke(r, 11.0, s, StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(r, 11.0, color(t.bg_active).gamma_multiply(0.4));
                    }
                    let y = r.center().y;
                    paint::gradient_text(
                        p,
                        pos2(r.left() + 30.0, y),
                        egui::Align2::CENTER_CENTER,
                        paint::icon_job(c, 22.0),
                        t,
                    );
                    let x = r.left() + 58.0;
                    line_at(
                        p,
                        x,
                        y - 10.0,
                        elided(p, name, 14.0, 600.0, color(t.fg_primary), r.width() - 70.0),
                    );
                    line_at(
                        p,
                        x,
                        y + 10.0,
                        elided(p, about, 12.0, 400.0, color(t.fg_muted), r.width() - 70.0),
                    );
                    focus_ring(ui, &resp, r, 11.0, t);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        *format = f;
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(8.0);
                footer(ui, |ui| {
                    go = button(ui, t, Some(icons::DOWNLOAD), "Export", Kind::Primary).clicked();
                    close |= button(ui, t, None, "Cancel", Kind::Ghost).clicked();
                });
            });
        });
        if go {
            self.pick(Pick::Export(id, *format));
        }
        !(gone || close || go)
    }

    fn go_to_dialog(&mut self, ctx: &egui::Context, text: &mut String) -> bool {
        let t = self.theme;
        let lines = self.current().map_or(1, |d| d.buf.len_lines());
        let mut go = false;
        let gone = modal(ctx, t, "Go to line", 320.0, |ui| {
            pad(ui, |ui| {
                let hint = format!("Line number, 1 to {lines}");
                let id = Id::unique("go to");
                let r = field(ui, t, id, text, &hint, ui.available_width());
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                go = ui.input(|i| i.key_pressed(Key::Enter));
            });
        });
        if go {
            let mut parts = text.split([':', ',']).map(|s| s.trim().parse().ok());
            if let Some(line) = parts.next().flatten() {
                self.go_to_line(line, parts.next().flatten().unwrap_or(1));
            }
        }
        !(gone || go)
    }

    fn ask(
        &self,
        ctx: &egui::Context,
        icon: char,
        title: &str,
        body: &str,
        buttons: &[(&str, Kind)],
    ) -> Option<usize> {
        let t = self.theme;
        let mut hit = None;
        let gone = modal(ctx, t, title, 440.0, |ui| {
            pad(ui, |ui| {
                let (_, r) = ui.allocate_space(vec2(ui.available_width(), 40.0));
                let tile = Rect::from_min_size(r.min, Vec2::splat(38.0));
                paint::card(ui.painter(), tile, 10.0, t, Glass::Card);
                paint::gradient_text(
                    ui.painter(),
                    tile.center(),
                    egui::Align2::CENTER_CENTER,
                    paint::icon_job(icon, 19.0),
                    t,
                );
                let g = elided(
                    ui.painter(),
                    title,
                    16.0,
                    660.0,
                    color(t.fg_primary),
                    r.width() - 54.0,
                );
                line_at(ui.painter(), r.left() + 52.0, r.center().y, g);
                ui.add_space(12.0);
                ui.label(style::rich(body, 13.5, 400.0, color(t.fg_secondary)));
                ui.add_space(20.0);
                footer(ui, |ui| {
                    for (i, (name, kind)) in buttons.iter().enumerate() {
                        if button(ui, t, None, name, *kind).clicked() {
                            hit = Some(i);
                        }
                    }
                });
                // Enter takes the main button unless another one has the focus.
                if ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                    hit = Some(0);
                }
            });
        });
        hit.or_else(|| gone.then_some(usize::MAX))
    }

    fn close_dialog(&mut self, ctx: &egui::Context, id: u64) -> bool {
        let Some(i) = self.index(id) else {
            return false;
        };
        let title = format!("Save changes to {}?", self.docs[i].title);
        let body = "Your changes will be lost if you don't save them.";
        let b = [
            ("Save", Kind::Primary),
            ("Don't save", Kind::Danger),
            ("Cancel", Kind::Ghost),
        ];
        match self.ask(ctx, icons::SAVE, &title, body, &b) {
            None => return true,
            Some(0) => {
                self.docs[i].close_after_save = true;
                self.save(id);
            }
            Some(1) => self.drop_doc(id),
            Some(_) => {}
        }
        false
    }

    fn quit_dialog(&mut self, ctx: &egui::Context) -> bool {
        let names: Vec<_> = self
            .docs
            .iter()
            .filter(|d| d.is_dirty())
            .map(|d| d.title.as_str())
            .collect();
        let title = match names.len() {
            0 => return false,
            1 => "Save your changes before leaving?".to_owned(),
            n => format!("Save changes to {n} files before leaving?"),
        };
        let mut body = names
            .iter()
            .take(6)
            .map(|n| format!("•  {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        if names.len() > 6 {
            body += &format!("\nand {} more", names.len() - 6);
        }
        let b = [
            ("Save all", Kind::Primary),
            ("Quit without saving", Kind::Danger),
            ("Keep editing", Kind::Ghost),
        ];
        match self.ask(ctx, icons::SAVE, &title, &body, &b) {
            None => return true,
            Some(0) => self.quit_saving_all(),
            Some(1) => self.quit_discarding(),
            Some(_) => {}
        }
        false
    }

    fn encoding_dialog(&mut self, ctx: &egui::Context, id: u64, why: &str) -> bool {
        let Some(i) = self.index(id) else {
            return false;
        };
        let b = [("Save as UTF-8", Kind::Primary), ("Cancel", Kind::Ghost)];
        match self.ask(
            ctx,
            icons::TRIANGLE_ALERT,
            "Save as UTF-8 instead?",
            why,
            &b,
        ) {
            None => return true,
            Some(0) => {
                self.docs[i].encoding = TextEncoding::Utf8;
                self.save(id);
            }
            Some(_) => {}
        }
        false
    }

    fn trash_dialog(&mut self, ctx: &egui::Context, path: &Path) -> bool {
        let title = format!("Move {} to the trash?", file_name(path));
        let body = "You can bring it back from the trash of your system.";
        let b = [("Move to trash", Kind::Danger), ("Cancel", Kind::Ghost)];
        match self.ask(ctx, icons::TRASH_2, &title, body, &b) {
            None => return true,
            Some(0) => {
                let p = path.to_owned();
                self.file_op(move || fsops::trash(&p).map(|()| FileOp::Trashed(p)));
            }
            Some(_) => {}
        }
        false
    }
}

fn pad(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(20).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui);
    });
}

/// Buttons along the right edge, the main one last.
fn footer(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), 36.0);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            f(ui);
        },
    );
}

fn heading(ui: &mut Ui, t: &Theme, title: &str, about: &str) {
    ui.label(style::rich(title, 16.0, 660.0, color(t.fg_primary)));
    ui.add_space(3.0);
    ui.label(style::rich(about, 12.5, 400.0, color(t.fg_muted)));
    ui.add_space(10.0);
}

/// A row with a name and hint on the left and a control on the right.
fn setting(ui: &mut Ui, t: &Theme, name: &str, hint: &str, f: impl FnOnce(&mut Ui)) {
    let h = if hint.is_empty() { 40.0 } else { 56.0 };
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), h));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut c = ui.new_child(UiBuilder::new().id_salt(name).max_rect(r).layout(layout));
    f(&mut c);
    let room = c.min_rect().left() - r.left() - 14.0;
    let p = ui.painter();
    let y = r.center().y;
    let dy = if hint.is_empty() { 0.0 } else { 9.0 };
    line_at(
        p,
        r.left(),
        y - dy,
        elided(p, name, 13.5, 550.0, color(t.fg_primary), room),
    );
    if !hint.is_empty() {
        line_at(
            p,
            r.left(),
            y + dy,
            elided(p, hint, 12.0, 400.0, color(t.fg_muted), room),
        );
    }
    p.hline(
        r.x_range(),
        r.bottom(),
        Stroke::new(1.0, paint::edge(t).gamma_multiply(0.6)),
    );
}

fn choice<T: PartialEq + Clone>(
    ui: &mut Ui,
    t: &Theme,
    name: &str,
    value: &mut T,
    all: &[T],
    show: impl Fn(&T) -> String,
) {
    let text = show(value);
    let (r, resp) = ui.allocate_exact_size(vec2(180.0, 32.0), Sense::click());
    resp.widget_info(|| {
        let mut i = WidgetInfo::labeled(Role::ComboBox, true, name);
        i.current_text_value = Some(text.clone());
        i
    });
    let p = ui.painter();
    paint::card(p, r, 8.0, t, Glass::Card);
    if resp.hovered() {
        p.rect_filled(r, 8.0, color(t.bg_active).gamma_multiply(0.4));
    }
    line_at(
        p,
        r.left() + 12.0,
        r.center().y,
        elided(p, &text, 13.0, 450.0, color(t.fg_primary), 136.0),
    );
    paint::icon(
        p,
        pos2(r.right() - 16.0, r.center().y),
        icons::CHEVRON_DOWN,
        14.0,
        color(t.fg_muted),
    );
    focus_ring(ui, &resp, r, 8.0, t);
    egui::Popup::menu(&resp)
        .width(180.0)
        .frame(widgets::popup_frame(t))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for v in all {
                if widgets::Row::new(&show(v))
                    .on(v == value)
                    .show(ui, t)
                    .clicked()
                {
                    *value = v.clone();
                }
            }
        });
}

fn shortcuts(ui: &mut Ui, t: &Theme) {
    heading(
        ui,
        t,
        "Keyboard shortcuts",
        "Every command is also in the command palette.",
    );
    let mut last = "";
    for c in COMMANDS {
        let Some(chord) = c.chord else { continue };
        if c.category != last {
            last = c.category;
            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 34.0));
            caption(ui.painter(), t, r.left(), r.center().y + 4.0, last);
        }
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 32.0));
        let p = ui.painter();
        line_at(
            p,
            r.left(),
            r.center().y,
            elided(
                p,
                c.title,
                13.0,
                450.0,
                color(t.fg_primary),
                r.width() - 140.0,
            ),
        );
        keys_at(p, t, r.right(), r.center().y, chord);
    }
}

/// A small picture of the window in another theme.
fn theme_card(ui: &mut Ui, t: &Theme, x: &'static Theme, on: bool, w: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 116.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, x.name));
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
    let p = ui.painter();
    if on {
        paint::halo(p, r, 12.0, t, 0.35);
    }
    let shot = Rect::from_min_size(r.min, vec2(w, 78.0)).shrink(1.0);
    let clip = p.with_clip_rect(shot.intersect(p.clip_rect()));
    paint::card(p, r, 12.0, t, Glass::Card);
    p.rect_filled(r, 12.0, color(t.bg_active).gamma_multiply(hot * 0.5));
    paint::backdrop(&clip, shot, x);
    let side = shot.with_max_x(shot.left() + w * 0.26);
    clip.rect_filled(side, 0.0, paint::fill(x, Glass::Side));
    let page = Rect::from_min_max(pos2(side.right(), shot.top() + 13.0), shot.max);
    clip.rect_filled(page, 0.0, paint::fill(x, Glass::Editor));
    let pill = Rect::from_center_size(
        pos2(shot.center().x + w * 0.1, shot.top() + 7.0),
        vec2(26.0, 7.0),
    );
    paint::accent(&clip, pill, 3.5, x, 0.0);
    for (i, k) in [0.7, 0.5, 0.6].iter().enumerate() {
        let y = shot.top() + 18.0 + i as f32 * 9.0;
        let b = Rect::from_min_size(pos2(side.left() + 7.0, y), vec2(side.width() * k, 3.5));
        clip.rect_filled(b, 1.7, color(x.fg_muted).gamma_multiply(0.7));
    }
    let s = &x.syntax;
    for (i, (k, c)) in [
        (0.42, s.heading),
        (0.66, x.fg_primary),
        (0.52, s.string),
        (0.6, s.keyword),
        (0.34, s.link),
    ]
    .into_iter()
    .enumerate()
    {
        let y = page.top() + 9.0 + i as f32 * 10.0;
        let b = Rect::from_min_size(pos2(page.left() + 10.0, y), vec2(page.width() * k, 3.5));
        clip.rect_filled(b, 1.7, color(c).gamma_multiply(0.9));
    }
    // The square corners of the picture disappear behind the frame.
    let edge = if on {
        Stroke::new(2.0, color(t.accent))
    } else {
        Stroke::new(1.0, paint::edge(t))
    };
    p.rect_stroke(r, 12.0, edge, StrokeKind::Inside);
    let y = r.bottom() - 19.0;
    let mark = if on { 24.0 } else { 0.0 };
    line_at(
        p,
        r.left() + 12.0,
        y,
        elided(p, x.name, 13.0, 580.0, color(t.fg_primary), w - 24.0 - mark),
    );
    if on {
        paint::icon(
            p,
            pos2(r.right() - 18.0, y),
            icons::CHECK,
            15.0,
            color(t.accent),
        );
    }
    focus_ring(ui, &resp, r, 12.0, t);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(x.description)
        .clicked()
}
