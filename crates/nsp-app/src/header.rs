//! The title bar: where you are, how the document is shown, and what can be done with it.

use crate::app::{NAME, NspApp};
use crate::chrome::separator;
use crate::doc::{Doc, file_name};
use crate::icons;
use crate::motion;
use crate::paint::{self, Glass};
use crate::style::{self, color, step};
use crate::widgets::{MAC, Row, elided, focus_ring, icon_at, keys_at, line_at, menu};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Popup, Rect, RectAlign, Role, Sense, Ui, Vec2, ViewportCommand,
    WidgetInfo, pos2, vec2,
};
use nsp_core::commands::CommandId;
use nsp_core::session::ViewMode;

impl NspApp {
    /// Adds the capsules its controls stand on to `bars`, for the liquid themes.
    pub fn header(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        frame: &eframe::Frame,
        bars: &mut Vec<(Rect, f32, Glass)>,
    ) {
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
        let capsule = |from: f32, to: f32| {
            let c = Rect::from_x_y_ranges(from..=to, y - 18.0..=y + 18.0);
            (c, c.height() / 2.0, Glass::Bar)
        };

        let mut right = r.right();
        if !MAC {
            right = self.window_buttons(ui, r, maximized);
            if t.liquid {
                bars.push(capsule(right, r.right() - 8.0));
                right -= 8.0;
            }
            right -= 8.0;
        } else {
            right -= if t.liquid { 8.0 } else { 10.0 };
        }
        // The document can only be shown in another way if it is one that has a preview.
        let modes = self.current().is_some_and(Doc::is_markdown);
        for (c, name, id) in [
            (icons::ELLIPSIS, "More", None),
            (icons::SHARE, "Export document", Some(CommandId::Export)),
        ] {
            if id.is_some() && self.docs.is_empty() {
                continue;
            }
            let (size, step) = if t.liquid { (36.0, 44.0) } else { (32.0, 36.0) };
            let b = Rect::from_center_size(pos2(right - size / 2.0, y), Vec2::splat(size));
            right -= step;
            if t.liquid {
                bars.push((b, size / 2.0, Glass::Bar));
            }
            let resp = icon_at(ui, t, b, Id::unique(name), c, name, false);
            match id {
                Some(id) if resp.clicked() => self.run(id),
                Some(_) => {}
                None => self.more_menu(&resp),
            }
        }
        // Finding something is what a header is used for most, so it is a field that says so.
        // Where there is no room for it, the icon stays.
        let roomy = r.width() > if modes { 1000.0 } else { 720.0 };
        let h = if t.liquid { 36.0 } else { 32.0 };
        let w = if roomy { 216.0 } else { h };
        let find = Rect::from_min_max(pos2(right - w, y - h / 2.0), pos2(right, y + h / 2.0));
        right = find.left() - 8.0;
        if t.liquid {
            bars.push((find, h / 2.0, Glass::Bar));
        }
        if self.search_pill(ui, find, roomy) {
            self.run(CommandId::GoToFile);
        }

        let mut left = r.left() + if t.liquid { 14.0 } else { 12.0 };
        if MAC {
            frame.set_traffic_lights_position(
                &ctx,
                r.y_range(),
                // The first button lies in the middle of the window's round corner.
                if t.liquid { 19.0 } else { 14.0 },
            );
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            left += if full { 0.0 } else { 78.0 };
        }
        let total: f32 = MODES.iter().map(|m| m.2).sum::<f32>() + 6.0;
        let middle = (r.center().x - total / 2.0).min(right - total - 8.0);
        let most = if modes { middle } else { right } - 14.0;
        let end = self.place(ui, left, most, y);
        if t.liquid {
            let from = r.left() + 8.0;
            bars.push(capsule(from, end + 6.0));
        }
        if modes {
            let shell = Rect::from_min_size(pos2(middle, y - 16.0), vec2(total, 32.0));
            if t.liquid {
                bars.push(capsule(shell.left() - 2.0, shell.right() + 2.0));
            }
            self.mode_switch(ui, shell);
        }
    }

    /// Looks for a file or a command. Returns whether it was pressed.
    fn search_pill(&self, ui: &Ui, b: Rect, wide: bool) -> bool {
        let t = self.theme;
        let name = "Go to file or command";
        if !wide {
            return icon_at(ui, t, b, Id::unique(name), icons::SEARCH, name, false).clicked();
        }
        let p = ui.painter();
        let resp = ui.interact(b, Id::unique(name), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
        let round = b.height() / 2.0;
        if t.liquid {
            paint::round(p, b, round, paint::lift(t, 0.4 * hot));
            paint::glow(p, b, round, t, hot);
        } else {
            paint::control(p, b, round, t, hot);
        }
        let y = b.center().y;
        let fg = style::mix(t.fg_secondary, t.fg_primary, hot);
        paint::icon(p, pos2(b.left() + 19.0, y), icons::SEARCH, 16.0, fg);
        let mut end = b.right() - 8.0;
        if let Some(c) = CommandId::GoToFile.info().chord {
            end -= keys_at(p, t, end, y, c, step::CONTROL);
        }
        let x = b.left() + 34.0;
        line_at(
            p,
            x,
            y,
            elided(p, "Go to file", step::BODY, 450.0, fg, end - x - 8.0),
        );
        focus_ring(ui, &resp, b, round, t);
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// The logo and the way to the document. Pressing it looks for another one.
    fn place(&mut self, ui: &Ui, mut x: f32, most: f32, y: f32) -> f32 {
        let t = self.theme;
        let p = ui.painter().clone();
        if let Some(l) = &self.mark {
            let at = Rect::from_center_size(pos2(x + 12.0, y), Vec2::splat(24.0));
            p.image(l.id(), at, full_uv(), Color32::WHITE);
            x += 32.0;
        }
        let room = most - x - 8.0;
        if room < 60.0 {
            return x - 8.0;
        }
        let Some(d) = self.current() else {
            let g = elided(&p, NAME, step::BODY, 600.0, color(t.fg_primary), room);
            return x + line_at(&p, x, y, g);
        };
        let folder = d.path.as_deref().and_then(std::path::Path::parent);
        let title = elided(&p, &d.title, step::BODY, 600.0, color(t.fg_primary), room);
        // Inside the open folder the way starts there. Two steps are enough to know where.
        let steps: Vec<String> = match (folder, self.side.root()) {
            (Some(f), Some(root)) if f.starts_with(root) => {
                let inside = f.strip_prefix(root).unwrap_or(f);
                let inside = inside.iter().map(|s| s.to_string_lossy().into_owned());
                std::iter::once(file_name(root)).chain(inside).collect()
            }
            (Some(f), _) => vec![file_name(f)],
            _ => Vec::new(),
        };
        let skip = steps.len().saturating_sub(2);
        let way: String = steps[skip..].iter().map(|s| format!("{s}  /  ")).collect();
        let way = elided(&p, &way, step::BODY, 450.0, color(t.fg_muted), room);
        let full = title.size().x + way.size().x <= room;
        let width = title.size().x + if full { way.size().x } else { 0.0 };
        let b = Rect::from_min_size(pos2(x - 6.0, y - 14.0), vec2(width + 14.0, 28.0));
        let resp = ui.interact(b, Id::unique("place"), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Go to file"));
        let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
        paint::round(&p, b, b.height() / 2.0, paint::lift(t, 0.5 * hot));
        if full {
            x += line_at(&p, x, y, way);
        }
        line_at(&p, x, y, title);
        focus_ring(ui, &resp, b, b.height() / 2.0, t);
        let path = d
            .path
            .as_ref()
            .map_or_else(|| "Not saved yet".into(), |p| p.display().to_string());
        if resp.on_hover_text(path).clicked() {
            self.run(CommandId::GoToFile);
        }
        b.right()
    }

    /// Returns where they begin.
    fn window_buttons(&self, ui: &Ui, r: Rect, maximized: bool) -> f32 {
        let t = self.theme;
        let p = ui.painter();
        let mut right = r.right();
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
            // The outermost one reaches into the corner of the screen, where it is easy to hit.
            let extra = if t.liquid && c == icons::X { 8.0 } else { 0.0 };
            let w = if t.liquid { 38.0 } else { 44.0 };
            let b = Rect::from_min_max(pos2(right - w - extra, r.top()), pos2(right, r.bottom()));
            right = b.left();
            let resp = ui.interact(b, Id::unique(name), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
            let danger = c == icons::X;
            let shape = if t.liquid {
                Rect::from_center_size(b.center() - vec2(extra / 2.0, 0.0), Vec2::splat(28.0))
            } else {
                b
            };
            let f = if danger {
                Color32::from_rgb(0xe8, 0x35, 0x4a).gamma_multiply(hot)
            } else {
                paint::lift(t, 0.7 * hot)
            };
            paint::round(p, shape, if t.liquid { 14.0 } else { 0.0 }, f);
            let fg = color(t.fg_secondary);
            let fg = if danger {
                fg.lerp_to_gamma(Color32::WHITE, hot)
            } else {
                fg
            };
            let size = if danger { 16.0 } else { 14.0 };
            paint::icon(p, shape.center(), c, size, fg);
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(cmd);
            }
        }
        right
    }

    fn mode_switch(&mut self, ui: &Ui, shell: Rect) {
        let t = self.theme;
        let p = ui.painter();
        let round = shell.height() / 2.0;
        if !t.liquid {
            paint::card(p, shell, round, t, Glass::Card);
        }
        let shown = self.shown_mode();
        let mut x = shell.left() + 3.0;
        let places = MODES.map(|(m, name, w)| {
            let b = Rect::from_min_size(pos2(x, shell.top() + 3.0), vec2(w, 26.0));
            x += w;
            (m, name, b)
        });
        // One lens slides to the chosen mode. It leans towards another one that is pointed at.
        if let Some((_, _, b)) = places.iter().find(|m| m.0 == shown) {
            let ctx = ui.ctx();
            let mut to = *b;
            let over = ctx
                .pointer_hover_pos()
                .filter(|_| ui.rect_contains_pointer(shell));
            match over {
                Some(q) if q.x < b.left() => to.min.x -= 7.0,
                Some(q) if q.x > b.right() => to.max.x += 7.0,
                _ => {}
            }
            let to = to.translate(-shell.min.to_vec2());
            let pill = motion::slide(ctx, Id::unique("mode lens"), to, motion::LENS, true);
            let pill = pill.translate(shell.min.to_vec2());
            if t.liquid {
                p.add(paint::clear(p, pill, round - 3.0, t));
            } else {
                paint::halo(p, pill, round - 3.0, t, 0.4);
                paint::solid(p, pill, round - 3.0, t, 0.0);
            }
        }
        for (m, name, b) in places {
            let on = shown == m;
            let resp = ui.interact(b, Id::unique(("mode", name)), Sense::click());
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
            let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
            let fg = if on && t.liquid {
                color(t.fg_primary)
            } else if on {
                paint::on_solid(t)
            } else {
                style::mix(t.fg_secondary, t.fg_primary, hot)
            };
            let weight = if on { 600.0 } else { 500.0 };
            let g = p.layout_job(style::rich(name, step::BODY, weight, fg));
            p.galley(b.center() - g.size() / 2.0, g, fg);
            focus_ring(ui, &resp, b, round - 3.0, t);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.set_mode(m);
            }
        }
    }

    fn more_menu(&mut self, anchor: &egui::Response) {
        let t = self.theme;
        let popup = Popup::menu(anchor)
            .align(RectAlign::BOTTOM_END)
            .gap(6.0)
            .width(320.0);
        let empty = self.docs.is_empty();
        let r = menu(popup, t, |ui| {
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
                (3, icons::FILE_SEARCH, CommandId::GoToFile),
                (3, icons::COMMAND, CommandId::TogglePalette),
                (3, icons::PANEL_LEFT, CommandId::ToggleSidebar),
                (3, icons::SETTINGS, CommandId::Settings),
                (3, icons::INFO, CommandId::About),
            ] {
                // Saving and searching need something to save and search.
                if empty && matches!(i, 1 | 2) {
                    continue;
                }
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
        if let Some(id) = r.flatten() {
            self.run(id);
        }
    }
}

const MODES: [(ViewMode, &str, f32); 3] = [
    (ViewMode::Source, "Source", 74.0),
    (ViewMode::Preview, "Preview", 80.0),
    (ViewMode::Split, "Split", 62.0),
];

/// Commands a new group of the menu begins with.
fn run_starts(id: CommandId) -> bool {
    matches!(id, CommandId::Save | CommandId::Find | CommandId::GoToFile)
}

pub fn full_uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}
