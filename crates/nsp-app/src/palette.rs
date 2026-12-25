//! One field that finds files and commands.

use crate::app::{Msg, NspApp};
use crate::doc::file_name;
use crate::filetype;
use crate::icons;
use crate::paint;
use crate::style::{color, step, ui_font};
use crate::widgets::{self, Glide, caption, elided, focus_ring, keys_at, line_at};
use eframe::egui::{
    self, Id, Key, Margin, Modifiers, Rect, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use nsp_core::commands::{COMMANDS, Command, CommandId};
use nsp_core::fuzzy::fuzzy_match;
use nsp_core::search;
use std::path::PathBuf;
use std::sync::Arc;

/// So many files are shown at most. Another letter finds the rest faster than scrolling.
const FILES: usize = 40;
/// Commands shown below the files.
const EXTRA: usize = 5;

#[derive(Default)]
pub struct Palette {
    /// Looks for files first, not only for commands.
    files: bool,
    query: String,
    at: usize,
    started: bool,
    found: Vec<Hit>,
    /// What `found` belongs to: the text, and how many files were known.
    for_text: Option<(String, usize)>,
}

#[derive(Clone)]
enum Hit {
    Command(&'static Command),
    File(PathBuf),
}

impl Palette {
    pub fn commands() -> Self {
        Self::default()
    }

    pub fn files() -> Self {
        Self {
            files: true,
            ..Self::default()
        }
    }

    pub fn finds_files(&self) -> bool {
        self.files
    }
}

impl NspApp {
    /// Reads the names in the open folder, because they may have changed.
    pub fn list_all_files(&mut self) {
        let Some(root) = self.side.root().map(std::path::Path::to_owned) else {
            self.all_files = Arc::new(Vec::new());
            return;
        };
        self.bus.spawn(move || Msg::AllFiles(search::files(&root)));
    }

    fn look_up(&self, p: &Palette) -> Vec<Hit> {
        let q = p.query.trim();
        let mut commands: Vec<(&Command, f32)> = COMMANDS
            .iter()
            .filter(|c| !matches!(c.id, CommandId::TogglePalette | CommandId::GoToFile))
            .filter_map(|c| {
                if q.is_empty() {
                    return Some((c, 0.0));
                }
                fuzzy_match(q, &format!("{} {}", c.title, c.category)).map(|m| (c, m.score))
            })
            .collect();
        commands.sort_by(|a, b| b.1.total_cmp(&a.1));
        let commands = commands.into_iter().map(|c| Hit::Command(c.0));
        if !p.files {
            return commands.collect();
        }

        // What was used lately comes first, except for the document that is already shown.
        let here = self.current().and_then(|d| d.path.clone());
        let open = self.docs.iter().filter_map(|d| d.path.clone());
        let mut near: Vec<PathBuf> = Vec::new();
        for path in open.chain(self.recent.files.iter().cloned()) {
            if Some(&path) != here.as_ref() && !near.contains(&path) {
                near.push(path);
            }
        }
        if q.is_empty() {
            return near.into_iter().take(12).map(Hit::File).collect();
        }
        let root = self.side.root();
        let score = |path: &PathBuf| {
            // Most people type a part of the name, some a part of the way to it.
            let name = fuzzy_match(q, &file_name(path)).map(|m| m.score + 12.0);
            let way = root
                .and_then(|r| path.strip_prefix(r).ok())
                .and_then(|w| fuzzy_match(q, &w.to_string_lossy()))
                .map(|m| m.score);
            name.into_iter().chain(way).reduce(f32::max)
        };
        let mut files: Vec<(&PathBuf, f32)> = near
            .iter()
            .filter_map(|f| Some((f, score(f)? + 4.0)))
            .collect();
        let rest = self.all_files.iter().filter(|f| !near.contains(f));
        files.extend(rest.filter_map(|f| Some((f, score(f)?))));
        files.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let files = files.into_iter().take(FILES);
        let files = files.map(|f| Hit::File(f.0.clone()));
        files.chain(commands.take(EXTRA)).collect()
    }

    pub fn palette(&mut self, ctx: &egui::Context, p: &mut Palette) -> bool {
        let t = self.theme;
        // The sign other editors use to switch from files to commands.
        if p.files && p.query.starts_with('>') {
            p.files = false;
            p.query.remove(0);
            p.for_text = None;
        }
        let key = (p.query.trim().to_owned(), self.all_files.len());
        if p.for_text.as_ref() != Some(&key) {
            p.found = self.look_up(p);
            p.for_text = Some(key);
        }
        p.at = p.at.min(p.found.len().saturating_sub(1));
        let mut moved = false;
        let mut run = None;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                p.at = (p.at + 1).min(p.found.len().saturating_sub(1));
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                p.at = p.at.saturating_sub(1);
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                run = p.found.get(p.at).cloned();
            }
        });
        let top = (ctx.content_rect().height() * 0.12).min(110.0);
        let gone = widgets::dialog(ctx, t, "Command palette", 580.0, Some(top), |ui| {
            self.palette_field(ui, p);
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                if p.found.is_empty() {
                    let text = match (p.files, p.query.trim().is_empty()) {
                        (true, true) => "Type the name of a file or a command",
                        (true, false) => "No file or command with that name",
                        _ => "No command with that name",
                    };
                    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 60.0));
                    let c = color(t.fg_muted);
                    let g = elided(ui.painter(), text, step::BODY, 400.0, c, r.width());
                    let at = r.center() - g.size() / 2.0;
                    ui.painter().galley(at, g, c);
                }
                ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    let mut before = None;
                    let glide = Glide::new(ui, Id::unique("palette row"));
                    let mut chosen = None;
                    for (i, hit) in p.found.iter().enumerate() {
                        let file = matches!(hit, Hit::File(_));
                        if p.files && before != Some(file) {
                            let name = match (file, p.query.trim().is_empty()) {
                                (true, true) => "Open and recent",
                                (true, false) => "Files",
                                _ => "Commands",
                            };
                            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 26.0));
                            caption(ui.painter(), t, r.left() + 10.0, r.center().y, name);
                            before = Some(file);
                        }
                        let resp = self.palette_row(ui, hit, i == p.at, p.files);
                        if i == p.at {
                            chosen = Some((resp.rect, ui.clip_rect()));
                        }
                        if i == p.at && moved {
                            resp.scroll_to_me(None);
                        }
                        if resp.hovered() && ui.input(|i| i.pointer.is_moving()) {
                            p.at = i;
                        }
                        if resp.clicked() {
                            run = Some(hit.clone());
                        }
                    }
                    glide.finish(ui, t, chosen, step::CONTROL + 2.0, 0.85);
                });
            });
        });
        match run {
            Some(Hit::Command(c)) => self.run(c.id),
            Some(Hit::File(path)) => self.open(path, None),
            None => return !gone,
        }
        false
    }

    fn palette_field(&self, ui: &mut Ui, p: &mut Palette) {
        let t = self.theme;
        let (_, top) = ui.allocate_space(vec2(ui.available_width(), 52.0));
        let at = pos2(top.left() + 28.0, top.center().y);
        paint::icon(ui.painter(), at, icons::SEARCH, 17.0, color(t.accent));
        let room = Rect::from_min_max(top.min + vec2(48.0, 13.0), top.max - vec2(14.0, 0.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(room));
        let before = p.query.clone();
        let hint = if p.files {
            "Go to a file or command"
        } else {
            "Type a command"
        };
        let f = egui::TextEdit::singleline(&mut p.query)
            .id(Id::unique("command"))
            .hint_text(egui::RichText::new(hint).color(color(t.fg_muted)))
            .font(ui_font(step::TITLE))
            .text_color(color(t.fg_primary))
            .frame(egui::Frame::new().inner_margin(Margin::symmetric(0, 2)))
            .desired_width(f32::INFINITY)
            .show(&mut c)
            .response
            .response;
        if !p.started {
            p.started = true;
            f.request_focus();
        }
        if before != p.query {
            p.at = 0;
        }
        let line = Stroke::new(1.0, paint::edge(t));
        ui.painter().hline(top.x_range(), top.bottom(), line);
    }

    fn palette_row(&self, ui: &mut Ui, hit: &Hit, on: bool, files: bool) -> egui::Response {
        let t = self.theme;
        let size = vec2(ui.available_width(), step::TALL);
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        let p = ui.painter();
        let y = r.center().y;
        let mut right = r.right() - 10.0;
        let (muted, fg) = (color(t.fg_muted), color(t.fg_primary));
        let mut x = r.left() + 40.0;
        let text = match hit {
            Hit::File(path) => {
                let name = file_name(path);
                filetype::paint(p, pos2(r.left() + 21.0, y), 20.0, &name);
                let folder = path.parent().unwrap_or(path);
                let folder = match self.side.root().map(|r| (r, folder.strip_prefix(r))) {
                    Some((_, Ok(inside))) => inside.display().to_string(),
                    _ => folder.display().to_string(),
                };
                let title = elided(p, &name, step::BODY, 550.0, fg, right - x);
                let w = line_at(p, x, y, title);
                let g = elided(p, &folder, step::SMALL, 400.0, muted, right - x - w - 12.0);
                line_at(p, x + w + 10.0, y, g);
                name
            }
            Hit::Command(c) => {
                if let Some(k) = c.chord {
                    right -= keys_at(p, t, right, y, k);
                }
                if files {
                    let at = pos2(r.left() + 21.0, y);
                    paint::icon(p, at, icons::COMMAND, 15.0, color(t.fg_secondary));
                } else {
                    let g = elided(p, c.category, step::SMALL, 400.0, muted, 90.0);
                    line_at(p, r.left() + 14.0, y, g);
                    x = r.left() + 100.0;
                }
                let g = elided(p, c.title, step::BODY, 500.0, fg, right - x - 8.0);
                line_at(p, x, y, g);
                c.title.to_owned()
            }
        };
        resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, on, &text));
        focus_ring(ui, &resp, r, step::CONTROL, t);
        resp
    }
}
