//! The window: where everything goes, and the tabs and the panes themselves.
//!
//! There are two layouts. Most themes divide the window into panels that touch. In the
//! liquid themes the panels are sheets of glass that float over the page, so the text runs
//! on below the tabs and the status bar.

use crate::app::NspApp;
use crate::dialogs::THEME_GROUPS;
use crate::filetype;
use crate::icons;
use crate::motion;
use crate::paint::{self, Glass};
use crate::rail;
use crate::style::{color, step};
use crate::widgets::{Kind, MAC, Row, button, caption, elided, focus_ring, icon_at, line_at, menu};
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{
    self, Align, Color32, CursorIcon, Id, Popup, PopupCloseBehavior, Rect, RectAlign,
    ResizeDirection, Role, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, ViewportCommand, WidgetInfo,
    pos2, vec2,
};
use nsp_core::session::ViewMode;
use nsp_core::theme::{SYSTEM, THEMES, Theme};

const HEADER: f32 = 46.0;
const STATUS: f32 = 28.0;
const TABS: f32 = 40.0;
const MIN_PANE: f32 = 220.0;
const NOTICE: f32 = 46.0;
/// Below this width the side panel lies over the text instead of beside it.
const NARROW: f32 = 760.0;
/// Free space around the floating sheets, between them, and around the bars on them.
const MARGIN: f32 = step::WINDOW - step::PANEL;
const GAP: f32 = 8.0;
const INSET: f32 = step::PANEL - step::BAR;

/// Where everything goes in this frame.
struct Zones {
    header: Rect,
    status: Rect,
    rail: Rect,
    /// Where the side panel is, or was a moment ago, and whether it covers the page.
    side: Option<(Rect, bool)>,
    tabs: Rect,
    page: Rect,
    /// How much of the page's top and bottom lies under bars.
    pad: [f32; 2],
}

impl NspApp {
    pub fn draw(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let full = ui.ctx().content_rect();
        let t = self.theme;
        self.side.set_narrow(full.width() < NARROW);
        paint::move_lamp(ui.ctx(), full);
        let z = self.zones(ui.ctx(), full);
        // The desktop is a better scene than any that could be painted.
        if self.shows_desktop() {
            paint::backdrop(ui.painter(), full, t, paint::veil(t));
        } else if t.liquid {
            paint::scene(ui.painter(), full, z.page, step::PANEL, t);
        } else {
            paint::backdrop(ui.painter(), full, t, 1.0);
        }

        // The page comes first. Glass can only bend what is already there.
        let mut below = ui.new_child(UiBuilder::new().id_salt("page").max_rect(z.page));
        if t.liquid {
            // The text stops just before the round corners would cut it.
            below.set_clip_rect(z.page.shrink2(vec2(0.0, 4.0)));
        }
        let editor = if self.docs.is_empty() {
            self.welcome(ui, &mut below, z.page, z.pad);
            None
        } else {
            self.panes(ui, &mut below, z.page, z.pad)
        };

        if t.liquid {
            let mut fade = z.pad;
            if self.docs.is_empty() {
                fade[0] = 0.0;
            }
            paint::scroll_edges(ui.painter(), z.page.shrink(0.5), step::PANEL, fade, t);
            if !self.shows_desktop() {
                paint::page_edge(ui.painter(), z.page, step::PANEL, t);
            }
            paint::rim(ui.painter(), z.page, step::PANEL, t, 0.9);
        }

        let bars = ui.painter().add(Shape::Noop);
        let mut list = self.bars(ui, &z);
        let over = z.side.is_some_and(|s| s.1);
        if !over {
            self.side_sheet(ui, &z);
        }
        if !self.docs.is_empty() {
            self.tabs(ui, z.tabs);
        }
        self.header(ui, z.header, frame, &mut list);
        self.status_bar(ui, z.status);
        if t.liquid {
            let p = ui.painter();
            p.set(bars, paint::panes(p, &list, t));
        }
        if let Some(pane) = editor
            && self.finder.open
        {
            self.finder_card(ui, pane);
        }
        if over {
            self.side_sheet(ui, &z);
        }
        self.toast(ui, z.page.with_max_y(z.page.bottom() - z.pad[1]));
        self.dialogs(ui.ctx());
        if !MAC {
            resize_edges(ui, full);
        }
    }

    fn zones(&self, ctx: &egui::Context, full: Rect) -> Zones {
        let t = self.theme;
        let (margin, gap, header, inset) = if t.liquid {
            // The capsules in the header are 36 high and stand as far from the edge as the panels.
            (MARGIN, GAP, 36.0 + 2.0 * MARGIN, INSET)
        } else {
            (0.0, 0.0, HEADER, 0.0)
        };
        let header = Rect::from_min_size(full.min, vec2(full.width(), header));
        let mut body = Rect::from_min_max(
            pos2(full.left() + margin, header.bottom()),
            full.max - Vec2::splat(margin),
        );
        let mut status = Rect::from_min_max(pos2(body.left(), body.bottom() - STATUS), body.max);
        if !t.liquid {
            body.max.y = status.top();
        }
        // The names below the icons need some room, and a small window has better uses for it.
        let slim = !self.config.menu_names || full.width() < NARROW || body.height() < 390.0;
        let across = if slim { rail::SLIM } else { rail::WIDE };
        let rail = Rect::from_min_size(body.min, vec2(across, body.height()));

        let most = (body.width() - across - 2.0 * gap - 320.0).max(200.0);
        let width = (self.config.sidebar_width as f32).min(most);
        let shown = self.side.is_shown();
        let open = motion::toward(ctx, Id::unique("side slides"), shown, motion::PANEL);
        // The page takes its final size at once, so its text is laid out again only once.
        // The panel slides over it on its way out.
        let beside = shown && !self.side.narrow;
        let mut page = body.with_min_x(rail.right() + gap);
        if beside {
            page.min.x += width + gap;
        }
        let side = (open > 0.0).then(|| {
            let at = rail.right_top() + vec2(gap, 0.0);
            let r = Rect::from_min_size(at, vec2(width, body.height()));
            (
                r.translate(vec2(width * (open - 1.0), 0.0)).round_ui(),
                !beside,
            )
        });

        let mut tabs = Rect::from_min_size(page.min, vec2(page.width(), TABS));
        let mut pad = [8.0, 0.0];
        if t.liquid {
            tabs = Rect::from_min_size(
                page.min + Vec2::splat(inset),
                vec2(page.width() - 2.0 * inset, TABS - 4.0),
            );
            status = Rect::from_min_max(
                pos2(tabs.left(), page.bottom() - inset - STATUS),
                page.max - Vec2::splat(inset),
            );
            pad = [
                tabs.bottom() - page.top() + 8.0,
                page.bottom() - status.top() + 8.0,
            ];
            if self.docs.is_empty() {
                pad[0] = 8.0;
            }
        } else if !self.docs.is_empty() {
            page.min.y = tabs.bottom();
        }
        Zones {
            header,
            status,
            rail,
            side,
            tabs,
            page,
            pad,
        }
    }

    /// Paints what the bars of the docked themes stand on. The liquid themes have glass there,
    /// which is made of the returned list once every bar is in it.
    fn bars(&self, ui: &Ui, z: &Zones) -> Vec<(Rect, f32, Glass)> {
        let t = self.theme;
        if t.liquid {
            let mut bars = vec![(z.status, z.status.height() / 2.0, Glass::Strip)];
            if !self.docs.is_empty() {
                bars.push((z.tabs, step::BAR, Glass::Strip));
            }
            return bars;
        }
        let p = ui.painter();
        let line = Stroke::new(1.0, paint::edge(t));
        for r in [z.header, z.rail, z.status] {
            p.rect_filled(r, 0.0, paint::fill(t, Glass::Bar));
        }
        p.hline(z.header.x_range(), z.header.bottom(), line);
        p.vline(z.rail.right(), z.rail.y_range(), line);
        p.hline(z.status.x_range(), z.status.top(), line);
        Vec::new()
    }

    /// The rail and the side panel. In a narrow window the panel is a drawer over the page.
    fn side_sheet(&mut self, ui: &mut Ui, z: &Zones) {
        let t = self.theme;
        let p = ui.painter().clone();
        let over = z.side.is_some_and(|s| s.1);
        // Nothing below the rail may react to what happens on it.
        ui.interact(z.rail, Id::unique("rail"), Sense::click_and_drag());
        if let Some((side, _)) = z.side {
            // It slides out from behind the rail.
            let from = z.rail.right() + if t.liquid { GAP } else { 0.0 };
            let seen = side.with_min_x(from);
            if t.liquid && seen.width() > 8.0 {
                let g = if over { Glass::Float } else { Glass::Side };
                p.add(paint::pane(&p, seen, step::PANEL, t, g));
            }
            if over && !t.liquid {
                // Its shadow falls on the page, but not on the rail.
                let clip = p.with_clip_rect(seen.with_max_x(seen.right() + 40.0));
                clip.add(paint::pane(&clip, side, 0.0, t, Glass::Menu));
            } else if !t.liquid {
                p.rect_filled(seen, 0.0, paint::fill(t, Glass::Side));
                let line = Stroke::new(1.0, paint::edge(t));
                p.vline(side.right(), side.y_range(), line);
            }
            let mut inner = ui.new_child(UiBuilder::new().id_salt("side").max_rect(side));
            inner.set_clip_rect(seen);
            inner.interact(seen, Id::unique("side panel"), Sense::click_and_drag());
            let opened = self.side.is_shown();
            self.sidebar(&mut inner, side);
            if opened && over {
                // A press beside the drawer puts it away.
                let pressed = ui.input(|i| {
                    let at = i
                        .pointer
                        .interact_pos()
                        .filter(|_| i.pointer.primary_pressed());
                    at.is_some_and(|q| !side.contains(q) && !z.rail.contains(q))
                });
                if pressed && self.dialog.is_none() && !Popup::is_any_open(ui.ctx()) {
                    self.side.set_shown(false);
                }
            } else if opened {
                let x = side.right() + if t.liquid { GAP / 2.0 } else { 0.0 };
                if let Some(x) = divider(ui, x, side, "side", t) {
                    let w = x - side.left();
                    self.config.sidebar_width = w.clamp(240.0, 400.0) as u32;
                }
            }
        }
        self.rail(ui, z.rail);
    }

    pub fn theme_menu(&mut self, anchor: &egui::Response, align: RectAlign) {
        let t = self.theme;
        let popup = Popup::menu(anchor)
            .align(align)
            .gap(8.0)
            .width(250.0)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let picked = menu(popup, t, |ui| {
            let mut picked = None;
            let system = self.config.theme == SYSTEM;
            let row = Row::new("Match the system").icon(icons::MONITOR).on(system);
            if row.show(ui, t).clicked() {
                picked = Some(SYSTEM);
            }
            separator(ui, t);
            let opened = motion::first_frame(ui.ctx(), Id::unique("theme menu"));
            egui::ScrollArea::vertical()
                // Cuts a row in half, which shows that more of them follow.
                .max_height(408.0)
                .show(ui, |ui| {
                    for (name, belongs) in THEME_GROUPS {
                        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 28.0));
                        caption(ui.painter(), t, r.left() + 10.0, r.center().y + 2.0, name);
                        for theme in THEMES.iter().filter(|x| belongs(x)) {
                            let on = !system && theme.id == t.id;
                            let r = Row::new(theme.name).icon(' ').on(on).show(ui, t);
                            let c = pos2(r.rect.left() + 18.0, r.rect.center().y);
                            swatch(ui.painter(), c, theme);
                            if on {
                                let c = pos2(r.rect.right() - 16.0, r.rect.center().y);
                                paint::icon(ui.painter(), c, icons::CHECK, 14.0, color(t.accent));
                                if opened {
                                    let at_once = egui::style::ScrollAnimation::none();
                                    r.scroll_to_me_animation(Some(Align::Center), at_once);
                                }
                            }
                            if r.clicked() {
                                picked = Some(theme.id);
                            }
                        }
                    }
                });
            picked
        });
        if let Some(id) = picked.flatten() {
            self.config.theme = id.into();
        }
    }

    // ---- Tabs ----

    fn tabs(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let line = Stroke::new(1.0, paint::edge(t));
        // Nothing below a bar may react to what happens on it.
        ui.interact(r, Id::unique("tab bar"), Sense::click_and_drag());
        if !t.liquid {
            let fill = paint::fill(t, Glass::Bar).gamma_multiply(0.6);
            ui.painter().rect_filled(r, 0.0, fill);
            ui.painter().hline(r.x_range(), r.bottom(), line);
        }
        let edge = if t.liquid { 18.0 } else { 24.0 };
        let plus = Rect::from_center_size(pos2(r.right() - edge, r.center().y), Vec2::splat(28.0));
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
        let strip = if t.liquid {
            Rect::from_min_max(
                r.min + Vec2::splat(4.0),
                pos2(plus.left() - 4.0, r.bottom() - 4.0),
            )
        } else {
            let end = pos2(plus.left() - 6.0, r.bottom() + 1.0);
            Rect::from_min_max(r.min + vec2(8.0, 5.0), end)
        };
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
                    // One piece of glass marks the open document and slides to the next one.
                    let slot = ui.painter().add(Shape::Noop);
                    let start = ui.cursor().left();
                    let mut marked = None;
                    for (i, d) in self.docs.iter().enumerate() {
                        let on = i == self.active;
                        let fg = color(if on { t.fg_primary } else { t.fg_secondary });
                        let weight = if on { 550.0 } else { 450.0 };
                        let g = elided(ui.painter(), &d.title, 13.0, weight, fg, 180.0);
                        let size = vec2(g.size().x + 70.0, strip.height());
                        let (b, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, &d.title));
                        let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
                        let p = ui.painter();
                        let round = [step::CONTROL, step::CONTROL, 0.0, 0.0];
                        if t.liquid {
                            if on {
                                marked = Some(b);
                            } else {
                                paint::round(p, b, step::CONTROL, paint::lift(t, 0.5 * hot));
                            }
                        } else if on {
                            paint::round_each(p, b, round, paint::fill(t, Glass::Editor));
                            paint::ring_each(p, b, round, line);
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
                                step::CONTROL,
                                paint::accent_colors(t),
                                vec2(1.0, 0.0),
                            );
                        } else {
                            paint::round_each(p, b, round, paint::lift(t, 0.35 * hot));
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
                    if let Some(b) = marked {
                        // Measured from the first tab, so that scrolling doesn't move it.
                        let to = b.translate(vec2(-start, 0.0));
                        let id = Id::unique("tab lens");
                        let r = motion::slide(ui.ctx(), id, to, motion::LENS, true);
                        let r = r.translate(vec2(start, 0.0));
                        let p = ui.painter();
                        p.set(slot, paint::clear(p, r, step::CONTROL, t));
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

    /// The surface text stands on.
    pub fn surface(&self, ui: &Ui, r: Rect, page: Rect, fill: Color32) {
        let round = |x: f32, y: f32| {
            let corner = self.theme.liquid && r.contains(pos2(x, y));
            if corner { step::PANEL } else { 0.0 }
        };
        let inner = page.shrink(0.5);
        let corners = [
            round(inner.left(), inner.top()),
            round(inner.right(), inner.top()),
            round(inner.right(), inner.bottom()),
            round(inner.left(), inner.bottom()),
        ];
        let p = ui.painter();
        if self.theme.liquid && !self.shows_desktop() {
            let window = ui.ctx().content_rect();
            let r = r.intersect(page.shrink(paint::PAGE_EDGE));
            paint::page(p, r, window, corners, fill, self.theme);
        } else {
            paint::round_each(p, r, corners, fill);
        }
    }

    /// Draws the page and returns where the source is, if it is shown. `ui` is not cut to
    /// the text area, `below` is.
    fn panes(
        &mut self,
        ui: &mut Ui,
        below: &mut Ui,
        page: Rect,
        mut pad: [f32; 2],
    ) -> Option<Rect> {
        let t = self.theme;
        let mode = self.shown_mode();
        let split = mode == ViewMode::Split && page.width() >= MIN_PANE * 2.0;
        let at = if split {
            let at = page.left() + page.width() * self.config.split_ratio as f32;
            at.clamp(page.left() + MIN_PANE, page.right() - MIN_PANE)
                .round()
        } else if mode == ViewMode::Preview {
            page.left()
        } else {
            page.right()
        };
        let (left, right) = (page.with_max_x(at), page.with_min_x(at));
        if mode != ViewMode::Preview {
            self.surface(ui, left, page, paint::fill(t, Glass::Editor));
        }
        if split || mode == ViewMode::Preview {
            self.surface(ui, right, page, paint::fill(t, Glass::Preview));
        }
        // A notice moves the text down, but stays below the tabs.
        let notice = self.current().is_some_and(|d| d.conflict || d.lossy);
        let place = if t.liquid {
            let r = Rect::from_min_size(page.min, vec2(page.width(), NOTICE));
            r.translate(vec2(0.0, pad[0] - 2.0))
                .shrink2(vec2(INSET, 0.0))
        } else {
            Rect::from_min_size(page.min, vec2(page.width(), NOTICE))
        };
        if notice {
            pad[0] += NOTICE + if t.liquid { 4.0 } else { 0.0 };
        }

        let shown = |r: Rect| {
            r.translate(vec2(0.0, pad[0]))
                .with_max_y(page.bottom() - pad[1])
        };
        if split {
            let preview = self.preview_pane(below, right.with_min_x(at + 1.0), pad);
            let editor = self.editor_pane(below, left, pad);
            let line = Stroke::new(1.0, paint::edge(t));
            below.painter().vline(at, page.y_range(), line);
            if let Some(x) = divider(below, at, page, "split", t) {
                let share = f64::from((x - page.left()) / page.width());
                self.config.split_ratio = share.clamp(0.2, 0.8);
            }
            self.sync(editor, preview);
        } else if mode == ViewMode::Preview {
            self.preview_pane(below, page, pad);
        } else {
            self.editor_pane(below, page, pad);
        }
        if notice {
            self.notice(ui, place);
        }
        (mode != ViewMode::Preview).then(|| shown(left))
    }

    fn notice(&mut self, ui: &mut Ui, bar: Rect) {
        let Some(d) = self.current() else { return };
        let (id, conflict) = (d.id, d.conflict);
        let (icon, text, buttons): (_, _, &[&str]) = if conflict {
            let text = "This file changed on disk.";
            (icons::TRIANGLE_ALERT, text, &["Keep my changes", "Reload"])
        } else {
            let text =
                "This file isn't plain text. It is shown read only, so nothing gets damaged.";
            (icons::INFO, text, &["Save a copy"])
        };
        let t = self.theme;
        ui.interact(bar, Id::unique("notice"), Sense::click_and_drag());
        let p = ui.painter().clone();
        let tint = color(t.warning).gamma_multiply(0.14);
        let line = Stroke::new(1.0, color(t.warning).gamma_multiply(0.5));
        if t.liquid {
            p.add(paint::pane(&p, bar, step::BAR, t, Glass::Float));
            paint::round(&p, bar, step::BAR, tint);
            paint::ring(&p, bar, step::BAR, line);
        } else {
            // The text scrolls by below, so the colour needs something solid to stand on.
            p.rect_filled(
                bar,
                0.0,
                color(t.bg_app).lerp_to_gamma(color(t.warning), 0.14),
            );
            p.hline(bar.x_range(), bar.bottom(), line);
        }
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
            let kind = if i == 0 { Kind::Primary } else { Kind::Glass };
            if button(&mut b, t, None, name, kind).clicked() {
                match *name {
                    "Reload" => self.take_disk_version(id),
                    "Keep my changes" => self.save_over(id),
                    _ => self.save_as(id),
                }
            }
        }
        let room = b.min_rect().left() - bar.left() - 56.0;
        let g = elided(&p, text, step::BODY, 500.0, color(t.fg_primary), room);
        line_at(&p, bar.left() + 42.0, bar.center().y, g);
    }
}

pub fn separator(ui: &mut Ui, t: &Theme) {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 9.0));
    ui.painter().hline(
        r.x_range().shrink(6.0),
        r.center().y,
        Stroke::new(1.0, paint::edge(t)),
    );
}

/// A small round sample of a theme.
fn swatch(p: &egui::Painter, c: egui::Pos2, t: &Theme) {
    let r = Rect::from_center_size(c, Vec2::splat(18.0));
    paint::round(p, r, 6.0, color(t.bg_app));
    let lit = if t.glass {
        paint::accent_colors(t)
    } else {
        [color(t.bg_raised), color(t.accent)]
    };
    paint::gradient(p, r.shrink(3.5), 5.5, lit, vec2(1.0, 1.0));
    paint::ring(p, r, 6.0, Stroke::new(1.0, color(t.border_strong)));
}

/// A line between two panes that can be dragged. Returns where it was dragged to.
fn divider(ui: &Ui, x: f32, r: Rect, name: &str, t: &Theme) -> Option<f32> {
    let grip = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, r.y_range());
    let resp = ui.interact(grip, Id::unique(("divider", name)), Sense::drag());
    resp.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, "Resize"));
    let hot = resp.hovered() || resp.dragged();
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    let k = ui.ctx().animate_bool(resp.id, hot);
    let c = color(t.accent).gamma_multiply(k);
    if t.liquid {
        let handle = Rect::from_center_size(pos2(x, r.center().y), vec2(4.0, 44.0));
        ui.painter().rect_filled(handle, 2.0, c);
    } else {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners of everything that lies inside something else have the same middle.
    #[test]
    fn corners_fit_into_each_other() {
        for (around, gap, inside) in [
            (step::WINDOW, MARGIN, step::PANEL),
            // The capsules in the header.
            (step::WINDOW, MARGIN, 36.0 / 2.0),
            (step::PANEL, INSET, step::BAR),
            (step::PANEL, INSET, STATUS / 2.0),
            (step::BAR, 4.0, step::CONTROL),
            (step::CONTROL, 4.0, step::CHIP),
            (step::PANEL, 8.0, step::CONTROL),
            (step::CARD, 6.0, step::CONTROL),
            (step::SHEET, 8.0, step::BAR),
        ] {
            assert_eq!(around - gap, inside, "{around} less {gap}");
        }
    }
}
