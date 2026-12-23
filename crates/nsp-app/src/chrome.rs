//! The frame around the text: title bar, rail, tabs, status bar and start page.

use crate::app::{NAME, NspApp};
use crate::dialogs::SettingsTab;
use crate::doc::{Doc, file_name};
use crate::icons;
use crate::paint::{self, Glass};
use crate::sidebar::Panel;
use crate::style::{self, color, ui_font};
use crate::widgets::{
    Kind, MAC, Row, button, caption, elided, focus_ring, icon_at, keys_at, line_at, popup_frame,
};
use crate::{filetype, widgets};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Id, Popup, PopupCloseBehavior, Rect,
    RectAlign, ResizeDirection, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    ViewportCommand, WidgetInfo, pos2, vec2,
};
use nsp_core::commands::CommandId;
use nsp_core::session::ViewMode;
use nsp_core::text_codec::{LineEnding, TextEncoding};
use nsp_core::theme::{SYSTEM, THEMES, Theme};

const HEADER: f32 = 46.0;
const STATUS: f32 = 28.0;
const RAIL: f32 = 48.0;
const TABS: f32 = 40.0;
const MIN_PANE: f32 = 220.0;

impl NspApp {
    pub fn draw(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let full = ui.ctx().content_rect();
        let t = self.theme;
        paint::backdrop(ui.painter(), full, t);
        let line = Stroke::new(1.0, paint::edge(t));

        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER));
        let status = Rect::from_min_max(pos2(full.left(), full.bottom() - STATUS), full.max);
        let body = Rect::from_min_max(header.left_bottom(), status.right_top());
        let rail = Rect::from_min_size(body.min, vec2(RAIL, body.height()));
        let mut main = body.with_min_x(rail.right());

        let p = ui.painter().clone();
        for r in [header, rail, status] {
            p.rect_filled(r, 0.0, paint::fill(t, Glass::Bar));
        }
        if self.side.visible {
            let most = (main.width() - 320.0).max(200.0);
            let w = (self.config.sidebar_width as f32).min(most);
            let side = Rect::from_min_size(main.min, vec2(w, main.height()));
            main = main.with_min_x(side.right());
            p.rect_filled(side, 0.0, paint::fill(t, Glass::Side));
            let mut inner = ui.new_child(UiBuilder::new().id_salt("side").max_rect(side));
            inner.set_clip_rect(side);
            self.sidebar(&mut inner, side);
            p.vline(side.right(), side.y_range(), line);
            if let Some(x) = divider(ui, side.right(), side, "side") {
                self.config.sidebar_width = (x - side.left()).clamp(240.0, 400.0) as u32;
            }
        }
        p.hline(full.x_range(), header.bottom(), line);
        p.vline(rail.right(), rail.y_range(), line);

        if self.docs.is_empty() {
            self.welcome(ui, main);
        } else {
            let tabs = Rect::from_min_size(main.min, vec2(main.width(), TABS));
            self.tabs(ui, tabs);
            self.panes(ui, main.with_min_y(tabs.bottom()));
        }
        p.hline(full.x_range(), status.top(), line);
        self.rail(ui, rail);
        self.header(ui, header, frame);
        self.status_bar(ui, status);
        self.toast(ui, main);
        self.dialogs(ui.ctx());
        if !MAC {
            resize_edges(ui, full);
        }
    }

    // ---- Title bar ----

    fn header(&mut self, ui: &mut Ui, r: Rect, frame: &eframe::Frame) {
        let t = self.theme;
        let ctx = ui.ctx().clone();
        let bar = ui.interact(r, Id::unique("title bar"), Sense::click_and_drag());
        if bar.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if bar.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        let y = r.center().y;
        let mut x = r.left() + 12.0;
        if MAC {
            frame.set_traffic_lights_position(&ctx, r.y_range(), 14.0);
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            x += if full { 0.0 } else { 72.0 };
        }
        let p = ui.painter().clone();
        if let Some(l) = &self.logo {
            let at = Rect::from_center_size(pos2(x + 12.0, y), Vec2::splat(24.0));
            p.image(l.id(), at, full_uv(), Color32::WHITE);
            x += 34.0;
        }
        let narrow = r.width() < 760.0;
        if !narrow {
            line_at(
                &p,
                x,
                y,
                elided(&p, NAME, 13.5, 550.0, color(t.fg_primary), 200.0),
            );
        }

        let mut right = r.right();
        if !MAC {
            for (c, name, cmd) in [
                (icons::X, "Close window", ViewportCommand::Close),
                (
                    if maximized {
                        icons::COPY
                    } else {
                        icons::SQUARE
                    },
                    if maximized { "Restore" } else { "Maximize" },
                    ViewportCommand::Maximized(!maximized),
                ),
                (icons::MINUS, "Minimize", ViewportCommand::Minimized(true)),
            ] {
                let b = Rect::from_min_max(pos2(right - 44.0, r.top()), pos2(right, r.bottom()));
                right = b.left();
                let resp = ui.interact(b, Id::unique(name), Sense::click());
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let hot = resp.hovered();
                let danger = hot && c == icons::X;
                if hot {
                    let f = if danger {
                        Color32::from_rgb(0xe8, 0x35, 0x4a)
                    } else {
                        color(t.bg_active).gamma_multiply(0.7)
                    };
                    p.rect_filled(b, 0.0, f);
                }
                let fg = if danger {
                    Color32::WHITE
                } else {
                    color(t.fg_secondary)
                };
                let size = if c == icons::X { 16.0 } else { 14.0 };
                paint::icon(&p, b.center(), c, size, fg);
                if resp.clicked() {
                    ctx.send_viewport_cmd(cmd);
                }
            }
            right -= 8.0;
        } else {
            right -= 10.0;
        }
        let slot = |right: &mut f32| {
            let b = Rect::from_center_size(pos2(*right - 15.0, y), Vec2::splat(30.0));
            *right -= 34.0;
            b
        };
        let more = icon_at(
            ui,
            t,
            slot(&mut right),
            Id::unique("more"),
            icons::ELLIPSIS,
            "More",
            false,
        );
        self.more_menu(&more);
        let b = slot(&mut right);
        if icon_at(
            ui,
            t,
            b,
            Id::unique("gear"),
            icons::SETTINGS,
            "Settings",
            false,
        )
        .clicked()
        {
            self.run(CommandId::Settings);
        }
        let b = slot(&mut right);
        if icon_at(
            ui,
            t,
            b,
            Id::unique("export"),
            icons::SHARE,
            "Export document",
            false,
        )
        .clicked()
        {
            self.run(CommandId::Export);
        }
        let b = slot(&mut right);
        let swap = icon_at(
            ui,
            t,
            b,
            Id::unique("swap"),
            icons::ARROW_LEFT_RIGHT,
            "Swap between source and preview",
            false,
        );
        if swap.clicked() {
            self.set_mode(match self.mode {
                ViewMode::Preview => ViewMode::Source,
                _ => ViewMode::Preview,
            });
        }
        self.mode_switch(ui, r, right);
    }

    fn mode_switch(&mut self, ui: &Ui, r: Rect, right: f32) {
        let t = self.theme;
        let w = [68.0, 72.0, 54.0];
        let total: f32 = w.iter().sum::<f32>() + 6.0;
        let left = (r.center().x - total / 2.0).min(right - total - 8.0);
        let shell = Rect::from_min_size(pos2(left, r.center().y - 16.0), vec2(total, 32.0));
        let p = ui.painter();
        paint::card(p, shell, 9.0, t, Glass::Card);
        let shown = self.shown_mode();
        let markdown = self.current().is_none_or(Doc::is_markdown);
        let mut x = shell.left() + 3.0;
        for ((m, name), w) in [
            (ViewMode::Source, "Source"),
            (ViewMode::Preview, "Preview"),
            (ViewMode::Split, "Split"),
        ]
        .into_iter()
        .zip(w)
        {
            let b = Rect::from_min_size(pos2(x, shell.top() + 3.0), vec2(w, 26.0));
            x += w;
            let on = shown == m;
            let enabled = markdown || m == ViewMode::Source;
            let resp = ui.interact(b, Id::unique(("mode", name)), Sense::click());
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, name));
            let fg = if on {
                paint::halo(p, b, 7.0, t, 0.4);
                paint::accent(p, b, 7.0, t, 0.0);
                color(t.gradient_fg)
            } else if !enabled {
                color(t.fg_muted).gamma_multiply(0.6)
            } else if resp.hovered() {
                color(t.fg_primary)
            } else {
                color(t.fg_secondary)
            };
            let g = p.layout_job(style::rich(name, 13.0, if on { 650.0 } else { 450.0 }, fg));
            p.galley(b.center() - g.size() / 2.0, g, fg);
            focus_ring(ui, &resp, b, 7.0, t);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.set_mode(m);
            }
        }
    }

    fn more_menu(&mut self, anchor: &egui::Response) {
        let t = self.theme;
        let r = Popup::menu(anchor)
            .align(RectAlign::BOTTOM_END)
            .gap(6.0)
            .width(310.0)
            .frame(popup_frame(t))
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut run = None;
                for (i, c, id) in [
                    (0, icons::FILE_PLUS, CommandId::NewFile),
                    (0, icons::FILE, CommandId::OpenFile),
                    (0, icons::FOLDER_OPEN, CommandId::OpenFolder),
                    (1, icons::SAVE, CommandId::Save),
                    (1, icons::SAVE, CommandId::SaveAs),
                    (1, icons::SHARE, CommandId::Export),
                    (2, icons::SEARCH, CommandId::Find),
                    (2, icons::REPLACE, CommandId::Replace),
                    (2, icons::HASH, CommandId::GoToLine),
                    (3, icons::COMMAND, CommandId::TogglePalette),
                    (3, icons::PANEL_LEFT, CommandId::ToggleSidebar),
                    (3, icons::SETTINGS, CommandId::Settings),
                    (3, icons::INFO, CommandId::About),
                ] {
                    if i > 0 && run_starts(id) {
                        separator(ui, t);
                    }
                    let info = id.info();
                    let row = Row::new(info.title).icon(c).chord(info.chord);
                    if row.show(ui, t).clicked() {
                        run = Some(id);
                    }
                }
                run
            });
        if let Some(id) = r.and_then(|r| r.inner) {
            self.run(id);
        }
    }

    // ---- Rail ----

    fn rail(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let mut y = r.top() + 8.0;
        for (panel, c, name) in [
            (Panel::Explorer, icons::FILES, "Explorer"),
            (Panel::Outline, icons::LIST, "Outline"),
            (Panel::Search, icons::SEARCH, "Search in workspace"),
        ] {
            let b = Rect::from_min_size(pos2(r.left() + 6.0, y), Vec2::splat(36.0));
            y += 40.0;
            let on = self.side.visible && self.side.panel == panel;
            if on {
                let bar = Rect::from_min_size(pos2(r.left(), b.top() + 7.0), vec2(3.0, 22.0));
                paint::gradient(
                    ui.painter(),
                    bar,
                    1.5,
                    paint::accent_colors(t),
                    vec2(0.0, 1.0),
                );
            }
            if icon_at(ui, t, b, Id::unique(("rail", name)), c, name, on).clicked() {
                if on {
                    self.side.visible = false;
                } else {
                    self.side.show(panel);
                }
            }
        }
        let mut y = r.bottom() - 44.0;
        let mut next = || {
            let b = Rect::from_min_size(pos2(r.left() + 6.0, y), Vec2::splat(36.0));
            y -= 40.0;
            b
        };
        if icon_at(
            ui,
            t,
            next(),
            Id::unique("help"),
            icons::CIRCLE_HELP,
            "Shortcuts and help",
            false,
        )
        .clicked()
        {
            self.show_settings(SettingsTab::Shortcuts);
        }
        let b = icon_at(
            ui,
            t,
            next(),
            Id::unique("theme"),
            icons::PALETTE,
            "Theme",
            false,
        );
        self.theme_menu(&b, RectAlign::RIGHT_END);
        if icon_at(
            ui,
            t,
            next(),
            Id::unique("rail gear"),
            icons::SETTINGS,
            "Settings",
            false,
        )
        .clicked()
        {
            self.run(CommandId::Settings);
        }
    }

    pub fn theme_menu(&mut self, anchor: &egui::Response, align: RectAlign) {
        let t = self.theme;
        let picked = Popup::menu(anchor)
            .align(align)
            .gap(8.0)
            .width(250.0)
            .frame(popup_frame(t))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut picked = None;
                let system = self.config.theme == SYSTEM;
                let row = Row::new("Match the system").icon(icons::MONITOR).on(system);
                if row.show(ui, t).clicked() {
                    picked = Some(SYSTEM);
                }
                separator(ui, t);
                egui::ScrollArea::vertical()
                    .max_height(403.0)
                    .show(ui, |ui| {
                        for theme in THEMES {
                            let on = !system && theme.id == t.id;
                            let r = Row::new(theme.name).icon(' ').on(on).show(ui, t);
                            let c = pos2(r.rect.left() + 18.0, r.rect.center().y);
                            swatch(ui.painter(), c, theme);
                            if on {
                                let c = pos2(r.rect.right() - 16.0, r.rect.center().y);
                                paint::icon(ui.painter(), c, icons::CHECK, 14.0, color(t.accent));
                            }
                            if r.clicked() {
                                picked = Some(theme.id);
                            }
                        }
                    });
                picked
            });
        if let Some(id) = picked.and_then(|r| r.inner) {
            self.config.theme = id.into();
        }
    }

    // ---- Tabs ----

    fn tabs(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let line = Stroke::new(1.0, paint::edge(t));
        ui.painter()
            .rect_filled(r, 0.0, paint::fill(t, Glass::Bar).gamma_multiply(0.6));
        ui.painter().hline(r.x_range(), r.bottom(), line);
        let plus = Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), Vec2::splat(28.0));
        if icon_at(
            ui,
            t,
            plus,
            Id::unique("new tab"),
            icons::PLUS,
            "New file",
            false,
        )
        .clicked()
        {
            self.new_file();
        }
        let strip = Rect::from_min_max(
            r.min + vec2(8.0, 5.0),
            pos2(plus.left() - 6.0, r.bottom() + 1.0),
        );
        let mut close = None;
        let mut show = None;
        let mut swap = None;
        let reveal = std::mem::take(&mut self.side.scroll_to_tab);
        let mut ui = ui.new_child(UiBuilder::new().id_salt("tabs").max_rect(strip));
        egui::ScrollArea::horizontal()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, d) in self.docs.iter().enumerate() {
                        let on = i == self.active;
                        let fg = color(if on { t.fg_primary } else { t.fg_secondary });
                        let weight = if on { 550.0 } else { 450.0 };
                        let g = elided(ui.painter(), &d.title, 13.0, weight, fg, 180.0);
                        let size = vec2(g.size().x + 70.0, strip.height());
                        let (b, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, &d.title));
                        let p = ui.painter();
                        let round = CornerRadius {
                            nw: 9,
                            ne: 9,
                            sw: 0,
                            se: 0,
                        };
                        if on {
                            p.rect_filled(b, round, paint::fill(t, Glass::Editor));
                            p.rect_stroke(b, round, line, StrokeKind::Inside);
                            // Covers the line under the strip, so the tab opens into the page.
                            let foot = Rect::from_min_max(
                                pos2(b.left() + 1.0, b.bottom() - 1.0),
                                b.max - vec2(1.0, 0.0),
                            );
                            p.rect_filled(foot, 0.0, color(t.bg_app));
                            let top = Rect::from_min_size(b.min, vec2(b.width(), 9.0));
                            let cut = p.with_clip_rect(
                                Rect::from_min_size(b.min, vec2(b.width(), 2.5))
                                    .intersect(p.clip_rect()),
                            );
                            paint::gradient(
                                &cut,
                                top.with_max_y(b.bottom()),
                                9.0,
                                paint::accent_colors(t),
                                vec2(1.0, 0.0),
                            );
                        } else if resp.hovered() {
                            p.rect_filled(b, round, color(t.bg_active).gamma_multiply(0.35));
                        }
                        let y = b.center().y;
                        filetype::paint(p, pos2(b.left() + 20.0, y), 18.0, &d.title);
                        line_at(p, b.left() + 36.0, y, g);
                        focus_ring(ui, &resp, b.shrink(2.0), 7.0, t);
                        let x =
                            Rect::from_center_size(pos2(b.right() - 18.0, y), Vec2::splat(20.0));
                        let over = ui.rect_contains_pointer(b);
                        if d.is_dirty() && !ui.rect_contains_pointer(x) {
                            let c = paint::accent_colors(t)[0];
                            ui.painter().circle_filled(x.center(), 4.0, c);
                        } else if on || over {
                            let id = resp.id.with("close");
                            let name = format!("Close {}", d.title);
                            if icon_at(ui, t, x, id, icons::X, &name, false).clicked() {
                                close = Some(d.id);
                            }
                        }
                        if d.is_dirty()
                            && ui.rect_contains_pointer(x)
                            && ui.input(|i| i.pointer.primary_clicked())
                        {
                            close = Some(d.id);
                        }
                        if resp.clicked() || resp.drag_started() {
                            show = Some(i);
                        }
                        if resp.middle_clicked() {
                            close = Some(d.id);
                        }
                        if resp.dragged()
                            && let Some(at) = resp.interact_pointer_pos()
                        {
                            if at.x < b.left() && i > 0 {
                                swap = Some((i, i - 1));
                            } else if at.x > b.right() && i + 1 < self.docs.len() {
                                swap = Some((i, i + 1));
                            }
                        }
                        if on && reveal {
                            resp.scroll_to_me(None);
                        }
                        let path = d
                            .path
                            .as_ref()
                            .map_or(d.title.clone(), |p| p.display().to_string());
                        resp.on_hover_text(path);
                    }
                });
            });
        if let Some((a, b)) = swap {
            self.docs.swap(a, b);
            self.active = b;
        } else if let Some(i) = show
            && close.is_none()
        {
            self.activate(i);
        }
        if let Some(id) = close {
            self.close(id);
        }
    }

    // ---- Panes ----

    fn panes(&mut self, ui: &mut Ui, mut r: Rect) {
        let t = self.theme;
        r = self.banners(ui, r);
        let line = Stroke::new(1.0, paint::edge(t));
        let mode = self.shown_mode();
        let split = mode == ViewMode::Split && r.width() >= MIN_PANE * 2.0;
        let mut editor = r;
        let mut synced = (false, false);
        if split {
            let at = r.left() + r.width() * self.config.split_ratio as f32;
            let at = at.clamp(r.left() + MIN_PANE, r.right() - MIN_PANE).round();
            editor = r.with_max_x(at);
            synced.1 = self.preview_pane(ui, r.with_min_x(at + 1.0));
            synced.0 = self.editor_pane(ui, editor);
            ui.painter().vline(at, r.y_range(), line);
            if let Some(x) = divider(ui, at, r, "split") {
                self.config.split_ratio = f64::from((x - r.left()) / r.width()).clamp(0.2, 0.8);
            }
            self.sync(synced.0, synced.1);
        } else if mode == ViewMode::Preview {
            self.preview_pane(ui, r);
        } else {
            self.editor_pane(ui, r);
        }
        if self.finder.open && mode != ViewMode::Preview {
            self.finder_card(ui, editor);
        }
    }

    fn banners(&mut self, ui: &mut Ui, r: Rect) -> Rect {
        let Some(d) = self.current() else { return r };
        let (id, conflict, lossy) = (d.id, d.conflict, d.lossy);
        let (icon, text, buttons): (_, _, &[&str]) = if conflict {
            let text = "This file changed on disk.";
            (icons::TRIANGLE_ALERT, text, &["Keep my changes", "Reload"])
        } else if lossy {
            let text =
                "This file isn't plain text. It is shown read only, so nothing gets damaged.";
            (icons::INFO, text, &["Save a copy"])
        } else {
            return r;
        };
        let t = self.theme;
        let bar = Rect::from_min_size(r.min, vec2(r.width(), 46.0));
        let p = ui.painter().clone();
        p.rect_filled(bar, 0.0, color(t.warning).gamma_multiply(0.14));
        p.hline(
            bar.x_range(),
            bar.bottom(),
            Stroke::new(1.0, color(t.warning).gamma_multiply(0.5)),
        );
        paint::icon(
            &p,
            pos2(bar.left() + 24.0, bar.center().y),
            icon,
            16.0,
            color(t.warning),
        );
        let mut right = bar;
        right.max.x -= 12.0;
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut b = ui.new_child(
            UiBuilder::new()
                .id_salt("banner")
                .max_rect(right)
                .layout(layout),
        );
        for (i, name) in buttons.iter().rev().enumerate() {
            let kind = if i == 0 { Kind::Primary } else { Kind::Ghost };
            if button(&mut b, t, None, name, kind).clicked() {
                match *name {
                    "Reload" => self.take_disk_version(id),
                    "Keep my changes" => self.save_over(id),
                    _ => self.save_as(id),
                }
            }
        }
        let room = b.min_rect().left() - bar.left() - 56.0;
        let g = elided(&p, text, 13.0, 500.0, color(t.fg_primary), room);
        line_at(&p, bar.left() + 42.0, bar.center().y, g);
        r.with_min_y(bar.bottom())
    }

    fn finder_card(&mut self, ui: &mut Ui, pane: Rect) {
        let t = self.theme;
        let w = 430.0_f32.min(pane.width() - 28.0);
        let h = if self.finder.replace { 88.0 } else { 48.0 };
        let card =
            Rect::from_min_size(pos2(pane.right() - w - 18.0, pane.top() + 10.0), vec2(w, h));
        // Swallows clicks, so they don't reach the text below.
        ui.interact(card, Id::unique("finder"), Sense::click_and_drag());
        let p = ui.painter().clone();
        p.add(popup_frame(t).shadow.as_shape(card, 12.0));
        paint::card(&p, card, 12.0, t, Glass::Popup);
        let inner = card.shrink2(vec2(8.0, 7.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("find").max_rect(inner));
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
            let field = widgets::field(ui, t, id, &mut self.finder.query, "Find", w - 268.0);
            if std::mem::take(&mut self.finder.focus) {
                field.request_focus();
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
            let (at, resp) = ui.allocate_exact_size(vec2(66.0, 30.0), Sense::hover());
            let fg = color(if bad { t.danger } else { t.fg_muted });
            ui.painter().text(
                at.center(),
                Align2::CENTER_CENTER,
                &count,
                ui_font(11.5),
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
                let r = widgets::field(ui, t, id, &mut self.finder.with, "Replace with", w - 268.0);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.replace(false);
                    r.request_focus();
                }
                ui.add_space(4.0);
                let b = |c, name| Row::new(name).icon(c);
                for (all, c, name, w) in [
                    (false, icons::REPLACE, "Replace", 92.0),
                    (true, icons::REPLACE_ALL, "All", 66.0),
                ] {
                    let hit = ui
                        .allocate_ui(vec2(w, 30.0), |ui| {
                            ui.set_width(w);
                            b(c, name).show(ui, t).clicked()
                        })
                        .inner;
                    if hit {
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

    // ---- Status bar ----

    fn status_bar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let p = ui.painter().clone();
        let y = r.center().y;
        let mut right = r.right() - 12.0;
        let wide = r.width() > 900.0;
        let item = |ui: &Ui, right: &mut f32, name: &str, text: &str, c: Color32, click: bool| {
            let g = p.layout_no_wrap(text.to_owned(), ui_font(11.5), c);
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
                p.rect_filled(b, 5.0, color(t.bg_active).gamma_multiply(0.7));
            }
            line_at(&p, b.left() + 5.0, y, g);
            if click {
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
        item(
            ui,
            &mut right,
            "Version",
            concat!("v", env!("CARGO_PKG_VERSION")),
            muted,
            false,
        );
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
            let mode = match self.shown_mode() {
                ViewMode::Source => "Source",
                ViewMode::Preview => "Preview",
                ViewMode::Split => "Split",
            };
            if wide {
                item(ui, &mut right, "View", mode, fg, false);
                bar(&mut right);
            }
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
                let g = p.layout_no_wrap(text, ui_font(11.5), muted);
                let room = right - r.left() - 40.0 - g.size().x;
                if room > 60.0 {
                    let s = elided(&p, &self.status, 11.5, 400.0, fg, room.min(460.0));
                    let x = r.left() + 12.0 + s.size().x + 18.0;
                    line_at(&p, r.left() + 12.0, y, s);
                    line_at(&p, x, y, g);
                    self.speak(ui, r);
                    return;
                }
            }
        }
        let room = right - r.left() - 24.0;
        line_at(
            &p,
            r.left() + 12.0,
            y,
            elided(&p, &self.status, 11.5, 400.0, fg, room),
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
        let r = Popup::menu(anchor)
            .align(RectAlign::TOP_END)
            .width(190.0)
            .frame(popup_frame(t))
            .show(|ui| {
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
        if let Some(e) = r.and_then(|r| r.inner).filter(|e| *e != d.eol && !d.lossy) {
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
        let r = Popup::menu(anchor)
            .align(RectAlign::TOP_END)
            .width(190.0)
            .frame(popup_frame(t))
            .show(|ui| {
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
        if let Some(e) = r
            .and_then(|r| r.inner)
            .filter(|e| *e != d.encoding && !d.lossy)
        {
            d.encoding = e;
            d.buf.mark_unsaved();
            self.status = format!("Will be saved as {}", e.label());
        }
    }

    fn toast(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let Some(toast) = &self.toast else { return };
        let area = egui::Area::new(Id::unique("toast"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(r.right_bottom() - vec2(18.0, 16.0));
        let mut gone = false;
        area.show(ui.ctx(), |ui| {
            popup_frame(t).inner_margin(12).show(ui, |ui| {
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

    // ---- Start page ----

    fn welcome(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        ui.painter()
            .rect_filled(r, 0.0, paint::fill(t, Glass::Preview).gamma_multiply(0.7));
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
                let slogan = style::rich("Focus. Read. Write. Organize.", 34.0_f32.min(w / 16.0), 750.0, Color32::WHITE);
                paint::gradient_text(ui.painter(), at.center(), Align2::CENTER_CENTER, slogan, t);
                ui.add_space(6.0);
                let sub = "A fast, light home for Markdown, notes and code. Everything stays on this computer.";
                let mut job = style::rich(sub, 14.0, 400.0, color(t.fg_secondary));
                job.halign = egui::Align::Center;
                ui.label(job);
                ui.add_space(22.0);
                let buttons = [
                    (icons::PLUS, "New document", Kind::Primary, CommandId::NewFile),
                    (icons::FILE, "Open file", Kind::Secondary, CommandId::OpenFile),
                    (icons::FOLDER_OPEN, "Open folder", Kind::Secondary, CommandId::OpenFolder),
                    (icons::COMMAND, "Commands", Kind::Ghost, CommandId::TogglePalette),
                ];
                let width: f32 = buttons
                    .iter()
                    .map(|b| ui.painter().layout_job(style::rich(b.1, 13.5, 600.0, Color32::WHITE)).size().x + 60.0)
                    .sum::<f32>()
                    - 10.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    ui.add_space(((w - width) / 2.0).max(0.0));
                    for (c, name, kind, id) in buttons {
                        if button(ui, t, Some(c), name, kind).clicked() {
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
        paint::card(ui.painter(), r, 14.0, t, Glass::Card);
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
        paint::card(p, r, 14.0, t, Glass::Card);
        caption(p, t, r.left() + 18.0, r.top() + 22.0, "Keyboard shortcuts");
        let mut y = r.top() + 54.0;
        for id in [
            CommandId::TogglePalette,
            CommandId::ShowSearch,
            CommandId::ViewSplit,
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

fn run_starts(id: CommandId) -> bool {
    matches!(
        id,
        CommandId::Save | CommandId::Find | CommandId::TogglePalette
    )
}

pub fn full_uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

pub fn separator(ui: &mut Ui, t: &Theme) {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 9.0));
    ui.painter().hline(
        r.x_range().shrink(6.0),
        r.center().y,
        Stroke::new(1.0, paint::edge(t)),
    );
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    s.cursor
        .set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
    s.store(ui.ctx(), id);
}

/// A small round sample of a theme.
fn swatch(p: &egui::Painter, c: egui::Pos2, t: &Theme) {
    let r = Rect::from_center_size(c, Vec2::splat(18.0));
    p.rect_filled(r, 6.0, color(t.bg_app));
    let lit = if t.glass {
        paint::accent_colors(t)
    } else {
        [color(t.bg_raised), color(t.accent)]
    };
    paint::gradient(p, r.shrink(3.5), 5.5, lit, vec2(1.0, 1.0));
    p.rect_stroke(
        r,
        6.0,
        Stroke::new(1.0, color(t.border_strong)),
        StrokeKind::Inside,
    );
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

/// A line between two panes that can be dragged. Returns where it was dragged to.
fn divider(ui: &Ui, x: f32, r: Rect, name: &str) -> Option<f32> {
    let grip = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, r.y_range());
    let resp = ui.interact(grip, Id::unique(("divider", name)), Sense::drag());
    resp.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, "Resize"));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        let c = ui.visuals().hyperlink_color;
        ui.painter().vline(x, r.y_range(), Stroke::new(2.0, c));
    }
    resp.dragged()
        .then(|| resp.interact_pointer_pos().map(|p| p.x))
        .flatten()
}

/// The window has no system frame, so its edges have to be grabbed here.
fn resize_edges(ui: &Ui, r: Rect) {
    let ctx = ui.ctx();
    let fixed = ctx.input(|i| {
        let v = i.viewport();
        v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false)
    });
    if fixed {
        return;
    }
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 12.0;
    let Some(at) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let near = |d: f32, by: f32| d.abs() <= by;
    let (l, rt) = (at.x - r.left(), r.right() - at.x);
    let (tp, b) = (at.y - r.top(), r.bottom() - at.y);
    let corner =
        |x: f32, y: f32| near(x, CORNER) && near(y, CORNER) && (near(x, EDGE) || near(y, EDGE));
    use ResizeDirection as D;
    let (dir, icon) = if corner(l, tp) {
        (D::NorthWest, CursorIcon::ResizeNorthWest)
    } else if corner(rt, tp) {
        (D::NorthEast, CursorIcon::ResizeNorthEast)
    } else if corner(l, b) {
        (D::SouthWest, CursorIcon::ResizeSouthWest)
    } else if corner(rt, b) {
        (D::SouthEast, CursorIcon::ResizeSouthEast)
    } else if near(l, EDGE) {
        (D::West, CursorIcon::ResizeWest)
    } else if near(rt, EDGE) {
        (D::East, CursorIcon::ResizeEast)
    } else if near(tp, EDGE) {
        (D::North, CursorIcon::ResizeNorth)
    } else if near(b, EDGE) {
        (D::South, CursorIcon::ResizeSouth)
    } else {
        return;
    };
    // An invisible sheet on top takes the press, so nothing below reacts to it.
    egui::Area::new(Id::unique("window edge"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at - Vec2::splat(4.0))
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::drag());
            ctx.set_cursor_icon(icon);
            if resp.drag_started() || resp.is_pointer_button_down_on() {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        });
}
