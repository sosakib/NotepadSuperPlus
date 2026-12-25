//! Everything that opens in the middle of the window.

use crate::app::{FileOp, Format, NAME, NspApp, Pick};
use crate::doc::file_name;
use crate::header::full_uv;
use crate::icons;
use crate::motion;
use crate::paint::{self, Glass};
use crate::palette::Palette;
use crate::rail::{MenuStyle, style_card};
use crate::style::{self, color, step};
use crate::widgets::{
    self, Kind, button, caption, elided, field, focus_ring, keys_at, line_at, modal, toggle,
};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Key, Rect, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use nsp_core::commands::{COMMANDS, CommandId};
use nsp_core::config::{ICON_DARK, ICON_LIGHT, ICON_THEME};
use nsp_core::fsops;
use nsp_core::text_codec::TextEncoding;
use nsp_core::theme::{SYSTEM, THEMES, Theme};
use std::path::{Path, PathBuf};

type Belongs = fn(&Theme) -> bool;

/// How the themes are sorted wherever one picks from them.
pub const THEME_GROUPS: [(&str, Belongs); 4] = [
    ("Liquid glass", |x| x.liquid),
    ("Glass, dark", |x| x.glass && !x.liquid && x.dark),
    ("Glass, light", |x| x.glass && !x.liquid && !x.dark),
    ("Classic", |x| !x.glass),
];

#[derive(Clone, Copy, PartialEq)]
pub enum SettingsTab {
    Appearance,
    Menu,
    Editor,
    Accessibility,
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
                !self.finder.focus && !(self.side.is_shown() && self.side.search.focus);
        }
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
            let slot = ui.painter().add(egui::Shape::Noop);
            for (id, c, name) in [
                (SettingsTab::Appearance, icons::PALETTE, "Appearance"),
                (SettingsTab::Menu, icons::PANEL_LEFT, "Side menu"),
                (SettingsTab::Editor, icons::TYPE, "Editor"),
                (
                    SettingsTab::Accessibility,
                    icons::ACCESSIBILITY,
                    "Accessibility",
                ),
                (SettingsTab::Shortcuts, icons::KEYBOARD, "Shortcuts"),
                (SettingsTab::About, icons::INFO, "About"),
            ] {
                let b = Rect::from_min_size(pos2(nav.left() + 10.0, y), vec2(150.0, 36.0));
                y += 40.0;
                let on = *tab == id;
                let resp = ui.interact(b, Id::unique(("settings", name)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, name));
                let p = ui.painter();
                let fg = if on && t.liquid {
                    let to = b.translate(-nav.min.to_vec2());
                    let at =
                        motion::slide(ctx, Id::unique("settings lens"), to, motion::LENS, true);
                    let at = at.translate(nav.min.to_vec2());
                    p.set(slot, paint::clear(p, at, step::CONTROL + 2.0, t));
                    color(t.fg_primary)
                } else if on {
                    paint::accent(p, b, step::CONTROL + 2.0, t, 0.0);
                    color(t.gradient_fg)
                } else {
                    if resp.hovered() {
                        paint::round(p, b, step::CONTROL + 2.0, paint::lift(t, 0.5));
                    }
                    color(t.fg_secondary)
                };
                let tone = if on && t.liquid { color(t.accent) } else { fg };
                paint::icon(p, pos2(b.left() + 20.0, b.center().y), c, 16.0, tone);
                line_at(
                    p,
                    b.left() + 38.0,
                    b.center().y,
                    elided(
                        p,
                        name,
                        step::BODY,
                        if on { 650.0 } else { 500.0 },
                        fg,
                        110.0,
                    ),
                );
                focus_ring(ui, &resp, b, step::CONTROL + 2.0, t);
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
                        SettingsTab::Menu => self.menu_settings(ui),
                        SettingsTab::Editor => self.editor_settings(ui),
                        SettingsTab::Accessibility => self.accessibility(ui),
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

    /// The light icons, the dark ones, or those that go with the theme.
    fn icon_setting(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let hint = if cfg!(target_os = "macos") {
            "In this window, on its files, and in the Dock while it is open."
        } else {
            "In this window, on its files, and in the taskbar while it is open."
        };
        let logos = [self.logo_of(false), self.logo_of(true)];
        setting(ui, t, "App icon", hint, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // From right to left.
            for (id, name) in [
                (ICON_THEME, "Icon that matches the theme"),
                (ICON_DARK, "Dark icon"),
                (ICON_LIGHT, "Light icon"),
            ] {
                if icon_tile(ui, t, id, name, &logos, self.config.icon == id) {
                    self.config.icon = id.into();
                }
            }
        });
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
            "Liquid Glass when the system is dark, Liquid Glass Light when it is light.",
            |ui| {
                toggle(ui, t, &mut on, "Match the system");
            },
        );
        if on != system {
            self.config.theme = if on { SYSTEM.into() } else { t.id.into() };
        }
        self.icon_setting(ui);
        for (name, belongs) in THEME_GROUPS {
            ui.add_space(14.0);
            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 22.0));
            caption(ui.painter(), t, r.left(), r.center().y, name);
            let list: Vec<&Theme> = THEMES.iter().filter(|x| belongs(x)).collect();
            let w = (ui.available_width() - 12.0 * 2.0) / 3.0;
            for row in list.chunks(3) {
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

    fn menu_settings(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let about = "How the menu at the left shows where you are. Point at one to try it.";
        heading(ui, t, "Side menu", about);
        let w = (ui.available_width() - 12.0 * 2.0) / 3.0;
        for row in MenuStyle::ALL.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for s in row {
                    let on = MenuStyle::of(&self.config.menu_style) == *s;
                    if style_card(ui, t, *s, on, w) {
                        self.config.menu_style = s.id().into();
                    }
                }
            });
            ui.add_space(12.0);
        }
        let hint = "Without them the menu is narrower. A small window always leaves them out.";
        setting(ui, t, "Names below the icons", hint, |ui| {
            toggle(ui, t, &mut self.config.menu_names, "Names below the icons");
        });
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

    fn accessibility(&mut self, ui: &mut Ui) {
        let t = self.theme;
        heading(
            ui,
            t,
            "Accessibility",
            "What is set up for the whole computer counts here as well.",
        );
        setting(
            ui,
            t,
            "Reduce transparency",
            "Solid panels, and no desktop behind the window.",
            |ui| {
                let on = &mut self.config.reduce_transparency;
                toggle(ui, t, on, "Reduce transparency");
            },
        );
        setting(
            ui,
            t,
            "Reduce motion",
            "Panels, menus and messages appear without moving.",
            |ui| {
                toggle(ui, t, &mut self.config.reduce_motion, "Reduce motion");
            },
        );
        setting(
            ui,
            t,
            "Zoom",
            "Size of the whole window. The text has its own size on the Editor page.",
            |ui| {
                // From right to left.
                if widgets::icon_button(ui, t, icons::PLUS, "Zoom in", false, 28.0).clicked() {
                    self.run(CommandId::ZoomIn);
                }
                let zoom = format!("{}%", 100 + self.config.zoom * 10);
                let (_, r) = ui.allocate_space(vec2(46.0, 28.0));
                let fg = color(t.fg_primary);
                let g = elided(ui.painter(), &zoom, step::BODY, 550.0, fg, 60.0);
                let at = r.center() - g.size() / 2.0;
                ui.painter().galley(at, g, fg);
                if widgets::icon_button(ui, t, icons::MINUS, "Zoom out", false, 28.0).clicked() {
                    self.run(CommandId::ZoomOut);
                }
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
                if button(ui, t, None, "Copy path", Kind::Glass).clicked() {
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
                    paint::card(p, r, step::CARD, t, Glass::Card);
                    if on {
                        let s = Stroke::new(1.5, color(t.accent));
                        paint::ring(p, r, step::CARD, s);
                    } else if resp.hovered() {
                        paint::glow(p, r, step::CARD, t, 1.0);
                        paint::round(p, r, step::CARD, paint::lift(t, 0.25));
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
                    focus_ring(ui, &resp, r, step::CARD, t);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        *format = f;
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(8.0);
                footer(ui, |ui| {
                    go = button(ui, t, Some(icons::DOWNLOAD), "Export", Kind::Primary).clicked();
                    close |= button(ui, t, None, "Cancel", Kind::Glass).clicked();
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
            ("Cancel", Kind::Glass),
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
            ("Keep editing", Kind::Glass),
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
        let b = [("Save as UTF-8", Kind::Primary), ("Cancel", Kind::Glass)];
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
        let b = [("Move to trash", Kind::Danger), ("Cancel", Kind::Glass)];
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
    paint::card(p, r, step::CONTROL, t, Glass::Card);
    if resp.hovered() {
        paint::round(p, r, step::CONTROL, paint::lift(t, 0.4));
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
    focus_ring(ui, &resp, r, step::CONTROL, t);
    widgets::menu(egui::Popup::menu(&resp).width(192.0), t, |ui| {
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

/// One of the icons to choose from, or half of each for the choice that changes.
fn icon_tile(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    name: &str,
    logos: &[Option<egui::TextureHandle>; 2],
    on: bool,
) -> bool {
    const ROUND: f32 = 13.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
    let p = ui.painter();
    paint::round(p, r, ROUND, paint::lift(t, 0.5 * hot));
    paint::glow(p, r, ROUND, t, 0.7 * hot);
    if on {
        let line = Stroke::new(2.0, color(t.accent));
        paint::ring(p, r, ROUND, line);
    }
    for (night, logo) in [false, true].into_iter().zip(logos) {
        let (from, to) = match (id, night) {
            (ICON_THEME, false) => (0.0, 0.5),
            (ICON_THEME, true) => (0.5, 1.0),
            (ICON_DARK, false) | (ICON_LIGHT, true) => continue,
            _ => (0.0, 1.0),
        };
        let part = |r: Rect| {
            Rect::from_x_y_ranges(
                egui::lerp(r.x_range(), from)..=egui::lerp(r.x_range(), to),
                r.y_range(),
            )
        };
        if let Some(l) = logo {
            p.image(l.id(), part(r.shrink(5.0)), part(full_uv()), Color32::WHITE);
        }
    }
    focus_ring(ui, &resp, r, ROUND, t);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
        .clicked()
}

/// A small picture of the window in another theme.
fn theme_card(ui: &mut Ui, t: &Theme, x: &'static Theme, on: bool, w: f32) -> bool {
    const ROUND: f32 = step::CARD;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 118.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, x.name));
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
    let p = ui.painter();
    if on {
        paint::halo(p, r, ROUND, t, 0.35);
    }
    paint::card(p, r, ROUND, t, Glass::Card);
    paint::round(p, r, ROUND, paint::lift(t, 0.3 * hot));
    paint::glow(p, r, ROUND, t, 0.7 * hot);

    let shot = Rect::from_min_size(r.min, vec2(w, 78.0)).shrink2(vec2(5.0, 0.0));
    let shot = shot.with_min_y(r.top() + 5.0);
    window_sketch(p, shot, ROUND - 5.0, x);

    let line = if on {
        Stroke::new(2.0, color(t.accent))
    } else {
        Stroke::new(1.0, paint::edge(t))
    };
    paint::ring(p, r, ROUND, line);
    let y = r.bottom() - 19.0;
    let mark = if on { 24.0 } else { 0.0 };
    let name = elided(
        p,
        x.name,
        step::BODY,
        580.0,
        color(t.fg_primary),
        w - 24.0 - mark,
    );
    line_at(p, r.left() + 12.0, y, name);
    if on {
        let at = pos2(r.right() - 18.0, y);
        paint::icon(p, at, icons::CHECK, 15.0, color(t.accent));
    }
    focus_ring(ui, &resp, r, ROUND, t);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(x.description)
        .clicked()
}

/// A small picture of the window in a theme, with the layout it would have.
fn window_sketch(p: &egui::Painter, r: Rect, radius: f32, x: &Theme) {
    paint::backdrop_rounded(p, r, radius, x);
    let gap = if x.liquid { 4.0 } else { 0.0 };
    let head = if x.liquid { 14.0 } else { 13.0 };
    let edge = r.left() + r.width() * if x.liquid { 0.32 } else { 0.26 };
    let side = Rect::from_min_max(
        if x.liquid {
            pos2(r.left() + gap + 10.0, r.top() + head)
        } else {
            r.min
        },
        pos2(edge, r.bottom() - gap),
    );
    let page = Rect::from_min_max(
        pos2(side.right() + gap, r.top() + head),
        pos2(r.right() - gap, r.bottom() - gap),
    );
    let round = |r: Rect, g: Glass| {
        let corners = if x.liquid {
            [5.0; 4]
        } else if g == Glass::Side {
            [radius, 0.0, 0.0, radius]
        } else {
            [0.0, 0.0, radius, 0.0]
        };
        paint::round_each(p, r, corners, paint::fill(x, g));
        if x.liquid {
            paint::ring_each(p, r, corners, Stroke::new(0.7, paint::edge(x)));
        }
    };
    paint::ring(p, r, radius, Stroke::new(1.0, paint::edge(x)));
    if x.liquid {
        // The rail with its lens.
        let rail = Rect::from_min_max(
            pos2(r.left() + gap, side.top()),
            pos2(r.left() + gap + 7.0, side.bottom()),
        );
        paint::round(p, rail, 3.5, paint::rail(x).body);
        let lens = Rect::from_center_size(rail.center_top() + vec2(0.0, 4.5), vec2(5.6, 7.0));
        p.rect_filled(lens, 2.4, color(x.gradient[0]));
    }
    round(side, Glass::Side);
    round(page, Glass::Editor);
    let middle = pos2(r.center().x + r.width() * 0.1, r.top() + head / 2.0);
    let pill = Rect::from_center_size(middle, vec2(26.0, 6.0));
    if x.liquid {
        p.add(paint::clear(p, pill, 3.0, x));
    } else {
        paint::solid(p, pill, 3.0, x, 0.0);
    }
    for (i, k) in [0.7, 0.5, 0.6].iter().enumerate() {
        let y = r.top() + 20.0 + i as f32 * 9.0;
        let b = Rect::from_min_size(
            pos2(side.left() + 6.0, y),
            vec2((side.width() - 4.0) * k, 3.0),
        );
        p.rect_filled(b, 1.5, color(x.fg_muted).gamma_multiply(0.7));
    }
    let s = &x.syntax;
    let lines = [
        (0.42, s.heading),
        (0.66, x.fg_primary),
        (0.52, s.string),
        (0.6, s.keyword),
        (0.34, s.link),
    ];
    let step = (page.height() - 12.0) / 5.0;
    for (i, (k, c)) in lines.into_iter().enumerate() {
        let y = page.top() + 8.0 + i as f32 * step;
        let b = Rect::from_min_size(pos2(page.left() + 9.0, y), vec2(page.width() * k, 3.0));
        p.rect_filled(b, 1.5, color(c).gamma_multiply(0.9));
    }
}
