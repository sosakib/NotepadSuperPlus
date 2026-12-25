//! The side panel: files, outline and search.

use crate::app::{FileOp, Msg, NspApp};
use crate::dialogs::Dialog;
use crate::doc::{Doc, file_name};
use crate::icons;
use crate::paint;
use crate::style::{self, color, step};
use crate::widgets::{
    Kind, Row, button, caption, elided, field, focus_ring, icon_button, line_at, menu, take_focus,
};
use crate::{filetype, widgets};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Key, Popup, Rect, RectAlign, Role, ScrollArea, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use nsp_core::commands::CommandId;
use nsp_core::error::NspResult;
use nsp_core::fsops::{self, Entry};
use nsp_core::search;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Panel {
    #[default]
    Explorer,
    Outline,
    Search,
}

pub struct Side {
    /// Shown beside the text, in a window with room for it.
    visible: bool,
    /// Shown over the text, in a narrow window. Never open when the window becomes narrow.
    drawer: bool,
    pub narrow: bool,
    pub panel: Panel,
    pub search: Search,
    pub scroll_to_tab: bool,
    root: Option<PathBuf>,
    listings: BTreeMap<PathBuf, Result<Vec<Entry>, String>>,
    expanded: BTreeSet<PathBuf>,
    edit: Option<Edit>,
}

struct Edit {
    /// The entry being renamed, or the folder something is created in.
    at: PathBuf,
    kind: EditKind,
    text: String,
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum EditKind {
    Rename,
    File,
    Folder,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            visible: true,
            drawer: false,
            narrow: false,
            panel: Panel::default(),
            search: Search::default(),
            scroll_to_tab: false,
            root: None,
            listings: BTreeMap::new(),
            expanded: BTreeSet::new(),
            edit: None,
        }
    }
}

impl Side {
    pub fn is_shown(&self) -> bool {
        if self.narrow {
            self.drawer
        } else {
            self.visible
        }
    }

    pub fn set_shown(&mut self, on: bool) {
        if self.narrow {
            self.drawer = on;
        } else {
            self.visible = on;
        }
    }

    pub fn set_narrow(&mut self, narrow: bool) {
        if self.narrow != narrow {
            self.narrow = narrow;
            self.drawer = false;
        }
    }

    /// Puts the drawer away once it has done its work.
    pub fn close_drawer(&mut self) {
        self.drawer = false;
    }

    pub fn show(&mut self, p: Panel) {
        self.set_shown(true);
        self.panel = p;
        // Without a folder there is no field to type in.
        self.search.focus = p == Panel::Search && self.root().is_some();
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn open_root(&mut self, root: PathBuf) {
        self.close_root();
        self.expanded.insert(root.clone());
        self.root = Some(root);
    }

    pub fn close_root(&mut self) {
        self.root = None;
        self.listings.clear();
        self.expanded.clear();
        self.edit = None;
        self.search.clear();
    }

    pub fn is_open(&self, dir: &Path) -> bool {
        self.expanded.contains(dir)
    }

    /// Its contents have arrived, which is some time after it was opened.
    #[cfg(test)]
    pub fn listed(&self, dir: &Path) -> bool {
        self.listings.contains_key(dir)
    }

    /// Every folder whose contents are on screen.
    pub fn dirs(&self) -> Vec<PathBuf> {
        self.expanded.iter().cloned().collect()
    }

    pub fn set_listing(&mut self, dir: PathBuf, r: NspResult<Vec<Entry>>) {
        if self.expanded.contains(&dir) {
            self.listings.insert(dir, r.map_err(|e| e.message));
        }
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        let moved: Vec<_> = self
            .expanded
            .iter()
            .filter_map(|p| p.strip_prefix(from).ok().map(|r| (p.clone(), to.join(r))))
            .collect();
        for (old, new) in moved {
            self.expanded.remove(&old);
            self.listings.remove(&old);
            self.expanded.insert(new);
        }
    }

    fn rows(&self, hidden: bool) -> Vec<TreeRow> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            self.collect(root, 0, hidden, &mut out);
        }
        out
    }

    fn collect(&self, dir: &Path, depth: usize, hidden: bool, out: &mut Vec<TreeRow>) {
        if let Some(e) = &self.edit
            && e.kind != EditKind::Rename
            && e.at == dir
        {
            out.push(TreeRow::Edit(depth));
        }
        match self.listings.get(dir) {
            Some(Ok(list)) => {
                for e in list.iter().filter(|e| hidden || !e.hidden) {
                    if self
                        .edit
                        .as_ref()
                        .is_some_and(|x| x.kind == EditKind::Rename && x.at == e.path)
                    {
                        out.push(TreeRow::Edit(depth));
                    } else {
                        out.push(TreeRow::Entry(depth, e.clone()));
                    }
                    if e.is_dir && self.expanded.contains(&e.path) {
                        self.collect(&e.path, depth + 1, hidden, out);
                    }
                }
            }
            Some(Err(m)) => out.push(TreeRow::Note(depth, m.clone())),
            None => out.push(TreeRow::Note(depth, "Loading…".into())),
        }
    }
}

enum TreeRow {
    Entry(usize, Entry),
    Edit(usize),
    Note(usize, String),
}

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub opts: search::Options,
    pub focus: bool,
    results: Option<search::Results>,
    status: String,
    asked: Option<(String, search::Options)>,
    due: Option<Instant>,
    seq: u64,
    busy: bool,
    cancel: Arc<AtomicBool>,
    folded: BTreeSet<PathBuf>,
}

impl Search {
    fn clear(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.results = None;
        self.status.clear();
        self.asked = None;
        self.busy = false;
        self.seq += 1;
    }

    pub fn done(&mut self, seq: u64, r: NspResult<Option<search::Results>>) {
        if seq != self.seq {
            return;
        }
        self.busy = false;
        match r {
            Ok(Some(r)) => {
                let s = if r.files_searched == 1 { "" } else { "s" };
                self.status = if r.total == 0 {
                    format!("No results in {} file{s}", r.files_searched)
                } else {
                    let plus = if r.truncated { "+" } else { "" };
                    let rs = if r.total == 1 { "" } else { "s" };
                    format!("{}{plus} result{rs} in {} file{s}", r.total, r.files.len())
                };
                self.results = Some(r);
            }
            Ok(None) => {}
            Err(e) => {
                self.results = None;
                self.status = e.message;
            }
        }
    }
}

enum TreeAction {
    Open(PathBuf),
    Toggle(PathBuf),
    New(PathBuf, EditKind),
    Rename(PathBuf),
    Duplicate(PathBuf),
    Trash(PathBuf),
    CopyPath(PathBuf),
}

impl NspApp {
    pub fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let name = match self.side.panel {
            Panel::Explorer => "Explorer",
            Panel::Outline => "Outline",
            Panel::Search => "Search",
        };
        caption(ui.painter(), t, r.left() + 14.0, r.top() + 22.0, name);
        let body = Rect::from_min_max(pos2(r.left() + 6.0, r.top() + 42.0), r.max - vec2(6.0, 0.0));
        let mut inner = ui.new_child(UiBuilder::new().id_salt(name).max_rect(body));
        inner.spacing_mut().item_spacing = vec2(6.0, 1.0);
        match self.side.panel {
            Panel::Explorer => {
                let b = Rect::from_center_size(
                    pos2(r.right() - 22.0, r.top() + 22.0),
                    Vec2::splat(26.0),
                );
                let plus = widgets::icon_at(ui, t, b, Id::unique("add"), icons::PLUS, "New", false);
                self.add_menu(&plus);
                if self.side.root.is_some() {
                    self.tree(&mut inner);
                } else {
                    self.no_folder(&mut inner);
                }
            }
            Panel::Outline => self.outline(&mut inner),
            Panel::Search => self.search_panel(&mut inner),
        }
    }

    fn add_menu(&mut self, anchor: &egui::Response) {
        let t = self.theme;
        let root = self.side.root.clone();
        let popup = Popup::menu(anchor)
            .align(RectAlign::BOTTOM_START)
            .width(232.0);
        let r = menu(popup, t, |ui| {
            let mut pick = None;
            let rows: &[(char, &str)] = if root.is_some() {
                &[
                    (icons::FILE_PLUS, "New file here…"),
                    (icons::FOLDER_PLUS, "New folder here…"),
                    (icons::EYE, "Show hidden files"),
                    (icons::REFRESH_CW, "Refresh"),
                    (icons::FOLDER_OPEN, "Open another folder…"),
                    (icons::X, "Close folder"),
                ]
            } else {
                &[
                    (icons::FILE_PLUS, "New document"),
                    (icons::FILE, "Open file…"),
                    (icons::FOLDER_OPEN, "Open folder…"),
                ]
            };
            for (c, name) in rows {
                let on = *name == "Show hidden files" && self.config.show_hidden_files;
                if Row::new(name).icon(*c).on(on).show(ui, t).clicked() {
                    pick = Some(*name);
                }
            }
            pick
        });
        let Some(name) = r.flatten() else {
            return;
        };
        match (name, root) {
            ("New file here…", Some(r)) => self.tree_do(TreeAction::New(r, EditKind::File)),
            ("New folder here…", Some(r)) => self.tree_do(TreeAction::New(r, EditKind::Folder)),
            ("Show hidden files", _) => {
                self.config.show_hidden_files = !self.config.show_hidden_files;
            }
            ("Refresh", _) => self.side.dirs().into_iter().for_each(|d| self.list(d)),
            ("Close folder", _) => self.close_folder(),
            ("New document", _) => self.run(CommandId::NewFile),
            ("Open file…", _) => self.run(CommandId::OpenFile),
            _ => self.run(CommandId::OpenFolder),
        }
    }

    fn no_folder(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let w = ui.available_width();
        let (_, r) = ui.allocate_space(vec2(w, 186.0));
        let p = ui.painter();
        let c = r.center().x;
        filetype::folder(
            p,
            pos2(c, r.top() + 32.0),
            32.0,
            true,
            paint::thin_colors(t),
        );
        let g = elided(
            p,
            "No folder open",
            step::LEAD,
            600.0,
            color(t.fg_primary),
            w,
        );
        p.galley(
            pos2(c - g.size().x / 2.0, r.top() + 62.0),
            g,
            Color32::WHITE,
        );
        let mut job = style::rich(
            "Open a folder to browse Markdown files.",
            step::SMALL,
            400.0,
            color(t.fg_muted),
        );
        job.wrap.max_width = w - 50.0;
        job.halign = egui::Align::Center;
        let g = p.layout_job(job);
        p.galley(pos2(c, r.top() + 86.0), g, Color32::WHITE);
        let row = Rect::from_min_size(pos2(r.left(), r.top() + 132.0), vec2(w, 36.0));
        let mut b = ui.new_child(UiBuilder::new().id_salt("open").max_rect(row));
        let mut run = None;
        b.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let size = |s: &str| {
                ui.painter()
                    .layout_job(style::rich(s, step::BODY, 600.0, Color32::WHITE))
                    .size()
                    .x
                    + 28.0
            };
            let total = size("Open folder") + size("Open file") + 10.0;
            ui.add_space(((w - total) / 2.0).max(0.0));
            if button(ui, t, None, "Open folder", Kind::Primary).clicked() {
                run = Some(CommandId::OpenFolder);
            }
            if button(ui, t, None, "Open file", Kind::Glass).clicked() {
                run = Some(CommandId::OpenFile);
            }
        });
        if let Some(c) = run {
            self.run(c);
        }
        if self.recent.files.is_empty() {
            return;
        }
        let (_, r) = ui.allocate_space(vec2(w, 30.0));
        caption(ui.painter(), t, r.left() + 10.0, r.center().y, "Recent");
        let list = self.recent.files.clone();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for path in list {
                if self.recent_row(ui, &path) {
                    self.open(path, None);
                }
            }
        });
    }

    fn tree_do(&mut self, a: TreeAction) {
        match a {
            TreeAction::Open(p) => self.open(p, None),
            TreeAction::Toggle(p) => {
                if !self.side.expanded.remove(&p) {
                    self.side.expanded.insert(p.clone());
                    self.list(p);
                }
            }
            TreeAction::New(at, kind) => {
                if self.side.expanded.insert(at.clone()) {
                    self.list(at.clone());
                }
                self.side.edit = Some(Edit {
                    at,
                    kind,
                    text: String::new(),
                    fresh: true,
                });
            }
            TreeAction::Rename(at) => {
                self.side.edit = Some(Edit {
                    text: file_name(&at),
                    at,
                    kind: EditKind::Rename,
                    fresh: true,
                });
            }
            TreeAction::Duplicate(p) => {
                self.file_op(move || fsops::duplicate(&p).map(FileOp::Duplicated))
            }
            TreeAction::Trash(p) => self.dialog = Some(Dialog::Trash(p)),
            TreeAction::CopyPath(p) => {
                self.ctx.copy_text(p.display().to_string());
                self.status = "Path copied".into();
            }
        }
    }

    fn finish_edit(&mut self) {
        let Some(e) = self.side.edit.take() else {
            return;
        };
        let name = e.text.trim().to_owned();
        if name.is_empty() {
            return;
        }
        match e.kind {
            EditKind::Rename if name == file_name(&e.at) => {}
            EditKind::Rename => self.file_op(move || {
                let to = fsops::rename(&e.at, &name)?;
                Ok(FileOp::Renamed(e.at, to))
            }),
            kind => self.file_op(move || {
                let dir = kind == EditKind::Folder;
                fsops::create(&e.at, &name, dir).map(|p| FileOp::Created(p, dir))
            }),
        }
    }

    fn tree(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some(root) = self.side.root.clone() else {
            return;
        };
        let w = ui.available_width();
        let (_, head) = ui.allocate_space(vec2(w, 28.0));
        let p = ui.painter();
        filetype::folder(
            p,
            pos2(head.left() + 18.0, head.center().y),
            13.0,
            true,
            paint::thin_colors(t),
        );
        let g = elided(
            p,
            &file_name(&root),
            13.0,
            650.0,
            color(t.fg_primary),
            w - 44.0,
        );
        line_at(p, head.left() + 34.0, head.center().y, g);
        let r = ui.interact(head, Id::unique("root"), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, file_name(&root)));
        let r = r.on_hover_text(root.display().to_string());
        let mut act = None;
        self.entry_menu(&r, &root, true, true, &mut act);

        let rows = self.side.rows(self.config.show_hidden_files);
        let active = self.current().and_then(|d| d.path.clone());
        let mut done = false;
        ScrollArea::vertical()
            .auto_shrink(false)
            .show_rows(ui, 28.0, rows.len(), |ui, range| {
                for row in &rows[range] {
                    match row {
                        TreeRow::Note(depth, text) => {
                            let (_, r) = ui.allocate_space(vec2(ui.available_width(), step::LINE));
                            let x = r.left() + 30.0 + *depth as f32 * 14.0;
                            let g = elided(
                                ui.painter(),
                                text,
                                12.5,
                                400.0,
                                color(t.fg_muted),
                                r.right() - x,
                            );
                            line_at(ui.painter(), x, r.center().y, g);
                        }
                        TreeRow::Edit(depth) => done |= self.edit_row(ui, *depth),
                        TreeRow::Entry(depth, e) => {
                            let on = active.as_ref() == Some(&e.path);
                            self.entry_row(ui, *depth, e, on, &mut act);
                        }
                    }
                }
            });
        if done {
            self.finish_edit();
        }
        if let Some(a) = act {
            self.tree_do(a);
        }
    }

    fn edit_row(&mut self, ui: &mut Ui, depth: usize) -> bool {
        let t = self.theme;
        let Some(e) = &mut self.side.edit else {
            return false;
        };
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), step::LINE));
        let r = r.with_min_x(r.left() + 24.0 + depth as f32 * 14.0);
        let mut c = ui.new_child(UiBuilder::new().id_salt("edit").max_rect(r));
        let hint = match e.kind {
            EditKind::Rename => "New name",
            EditKind::File => "File name",
            EditKind::Folder => "Folder name",
        };
        let id = Id::unique("tree edit");
        let f = field(&mut c, t, id, &mut e.text, hint, r.width());
        if std::mem::take(&mut e.fresh) {
            f.request_focus();
            // The name without its extension, ready to be typed over.
            let n = match e.text.rfind('.') {
                Some(i) if i > 0 => e.text[..i].chars().count(),
                _ => e.text.chars().count(),
            };
            use egui::text::{CCursor, CCursorRange};
            let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            s.cursor
                .set_char_range(Some(CCursorRange::two(CCursor::default(), CCursor::new(n))));
            s.store(ui.ctx(), id);
            return false;
        }
        if f.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.side.edit = None;
                return false;
            }
            return true;
        }
        false
    }

    fn entry_row(
        &self,
        ui: &mut Ui,
        depth: usize,
        e: &Entry,
        on: bool,
        act: &mut Option<TreeAction>,
    ) {
        let t = self.theme;
        let (r, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), step::LINE), Sense::click());
        let open = e.is_dir && self.side.expanded.contains(&e.path);
        resp.widget_info(|| {
            let mut i = WidgetInfo::labeled(Role::TreeItem, true, &e.name);
            i.selected = Some(on || open);
            i
        });
        let p = ui.painter();
        let hover = ui.rect_contains_pointer(r);
        if on || hover || resp.has_focus() {
            let k = if on { 0.8 } else { 0.4 };
            paint::round(p, r, step::CONTROL, paint::lift(t, k));
        }
        let y = r.center().y;
        let mut x = r.left() + 6.0 + depth as f32 * 14.0;
        if e.is_dir {
            let c = if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            };
            paint::icon(p, pos2(x + 6.0, y), c, 13.0, color(t.fg_muted));
            // Quieter than the open folder above them.
            let quiet = color(t.fg_secondary);
            let c = paint::thin_colors(t).map(|c| c.lerp_to_gamma(quiet, 0.22));
            filetype::folder(p, pos2(x + 23.0, y), 12.5, open, c);
        } else {
            filetype::paint(p, pos2(x + 23.0, y), 17.0, &e.name);
        }
        x += 38.0;
        let mut right = r.right() - 8.0;
        if hover && !e.is_dir {
            right -= 24.0;
        } else if hover {
            right -= 48.0;
        }
        let fg = if e.hidden {
            t.fg_muted
        } else if on {
            t.fg_primary
        } else {
            t.fg_secondary
        };
        line_at(
            p,
            x,
            y,
            elided(p, &e.name, step::BODY, 450.0, color(fg), right - x),
        );
        focus_ring(ui, &resp, r.shrink(1.0), step::CONTROL, t);
        if hover {
            let mut b = Rect::from_center_size(pos2(r.right() - 16.0, y), Vec2::splat(22.0));
            let list: &[(char, &str)] = if e.is_dir {
                &[
                    (icons::FOLDER_PLUS, "New folder in"),
                    (icons::FILE_PLUS, "New file in"),
                ]
            } else {
                &[(icons::PENCIL, "Rename")]
            };
            for (c, name) in list {
                let label = format!("{name} {}", e.name);
                if widgets::icon_at(ui, t, b, resp.id.with(name), *c, &label, false).clicked() {
                    *act = Some(match *name {
                        "Rename" => TreeAction::Rename(e.path.clone()),
                        "New file in" => TreeAction::New(e.path.clone(), EditKind::File),
                        _ => TreeAction::New(e.path.clone(), EditKind::Folder),
                    });
                }
                b = b.translate(vec2(-24.0, 0.0));
            }
        }
        if resp.has_focus() {
            ui.input(|i| {
                if i.key_pressed(Key::F2) {
                    *act = Some(TreeAction::Rename(e.path.clone()));
                } else if i.key_pressed(Key::Delete) {
                    *act = Some(TreeAction::Trash(e.path.clone()));
                }
            });
        }
        self.entry_menu(&resp, &e.path, e.is_dir, false, act);
        if resp.clicked() {
            *act = Some(if e.is_dir {
                TreeAction::Toggle(e.path.clone())
            } else {
                TreeAction::Open(e.path.clone())
            });
        }
    }

    fn entry_menu(
        &self,
        r: &egui::Response,
        path: &Path,
        dir: bool,
        root: bool,
        act: &mut Option<TreeAction>,
    ) {
        let t = self.theme;
        menu(Popup::context_menu(r).width(222.0), t, |ui| {
            let p = || path.to_owned();
            let mut row = |show: bool, c: char, name: &str, a: &dyn Fn() -> TreeAction| {
                if show && Row::new(name).icon(c).show(ui, t).clicked() {
                    *act = Some(a());
                }
            };
            row(dir, icons::FILE_PLUS, "New file…", &|| {
                TreeAction::New(p(), EditKind::File)
            });
            row(dir, icons::FOLDER_PLUS, "New folder…", &|| {
                TreeAction::New(p(), EditKind::Folder)
            });
            row(!root, icons::PENCIL, "Rename…", &|| {
                TreeAction::Rename(p())
            });
            row(!dir, icons::COPY, "Duplicate", &|| {
                TreeAction::Duplicate(p())
            });
            row(
                true,
                icons::LINK,
                "Copy path",
                &|| TreeAction::CopyPath(p()),
            );
            row(!root, icons::TRASH_2, "Move to trash", &|| {
                TreeAction::Trash(p())
            });
        });
    }

    fn empty(&self, ui: &mut Ui, c: char, title: &str, hint: &str) {
        let t = self.theme;
        let w = ui.available_width();
        let (_, r) = ui.allocate_space(vec2(w, 130.0));
        let p = ui.painter();
        let x = r.center().x;
        paint::gradient_text(
            p,
            pos2(x, r.top() + 34.0),
            egui::Align2::CENTER_CENTER,
            paint::icon_job(c, 28.0),
            t,
        );
        let g = elided(p, title, step::LEAD, 600.0, color(t.fg_primary), w);
        p.galley(
            pos2(x - g.size().x / 2.0, r.top() + 60.0),
            g,
            Color32::WHITE,
        );
        let mut job = style::rich(hint, step::SMALL, 400.0, color(t.fg_muted));
        job.wrap.max_width = w - 40.0;
        job.halign = egui::Align::Center;
        let g = p.layout_job(job);
        p.galley(pos2(x, r.top() + 84.0), g, Color32::WHITE);
    }

    fn outline(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let list = self
            .current()
            .filter(|d| d.is_markdown())
            .and_then(|d| d.rendered.clone());
        let Some(list) = list.filter(|r| !r.outline.is_empty()) else {
            self.empty(
                ui,
                icons::LIST_TREE,
                "No headings",
                "Document headings will appear here.",
            );
            return;
        };
        let here = self.current().map_or(0, |d: &Doc| match self.shown_mode() {
            nsp_core::session::ViewMode::Preview => d.preview.top_line() as usize + 1,
            _ => d.buf.line_of(d.buf.primary().head) + 1,
        });
        let now = list.outline.iter().rposition(|h| h.line <= here);
        let mut go = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            step::LINE,
            list.outline.len(),
            |ui, range| {
                for i in range {
                    let h = &list.outline[i];
                    let on = now == Some(i);
                    let (r, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), step::LINE),
                        Sense::click(),
                    );
                    resp.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, on, &h.text));
                    let p = ui.painter();
                    if on || resp.hovered() || resp.has_focus() {
                        let k = if on { 0.7 } else { 0.4 };
                        paint::round(p, r, step::CONTROL, paint::lift(t, k));
                    }
                    if on {
                        let bar = Rect::from_min_size(r.min + vec2(0.0, 7.0), vec2(3.0, 14.0));
                        paint::gradient(p, bar, 1.5, paint::accent_colors(t), vec2(0.0, 1.0));
                    }
                    let x = r.left() + 12.0 + f32::from(h.level.saturating_sub(1)) * 14.0;
                    let (weight, fg) = match h.level {
                        1 => (650.0, t.fg_primary),
                        2 => (550.0, t.fg_primary),
                        _ => (450.0, t.fg_secondary),
                    };
                    line_at(
                        p,
                        x,
                        r.center().y,
                        elided(
                            p,
                            &h.text,
                            step::BODY,
                            weight,
                            color(fg),
                            r.right() - x - 6.0,
                        ),
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        go = Some((h.line, h.id.clone()));
                    }
                }
            },
        );
        if let Some((line, id)) = go {
            self.go_to_line(line, 1);
            if let Some(d) = self.docs.get_mut(self.active) {
                d.view.scroll_to_line(line as f32 - 1.0);
                d.preview.go_to(&id);
            }
        }
    }

    fn search_panel(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some(root) = self.side.root.clone() else {
            self.empty(
                ui,
                icons::SEARCH,
                "No folder open",
                "Open a folder to search across its files.",
            );
            return;
        };
        let w = ui.available_width();
        let s = &mut self.side.search;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let r = field(
                ui,
                t,
                Id::unique("workspace search"),
                &mut s.query,
                "Search workspace…",
                w - 6.0,
            );
            take_focus(&r, &mut s.focus);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                s.due = Some(Instant::now());
                s.asked = None;
                r.request_focus();
            }
        });
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.add_space(2.0);
            for (on, c, name) in [
                (
                    &mut s.opts.case_sensitive,
                    icons::CASE_SENSITIVE,
                    "Match case",
                ),
                (&mut s.opts.whole_word, icons::WHOLE_WORD, "Whole word"),
                (&mut s.opts.regex, icons::REGEX, "Use regular expression"),
            ] {
                if icon_button(ui, t, c, name, *on, 26.0).clicked() {
                    *on = !*on;
                }
            }
            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 26.0));
            let text = if s.busy {
                "Searching…"
            } else {
                s.status.as_str()
            };
            let g = elided(
                ui.painter(),
                text,
                step::SMALL,
                400.0,
                color(t.fg_muted),
                r.width() - 6.0,
            );
            line_at(ui.painter(), r.right() - 6.0 - g.size().x, r.center().y, g);
        });
        ui.add_space(5.0);

        // Starts once typing pauses.
        let want = (s.query.trim().to_owned(), s.opts);
        if s.asked.as_ref() != Some(&want) {
            if want.0.is_empty() {
                s.clear();
                s.asked = Some(want);
            } else {
                let now = Instant::now();
                let due = *s.due.get_or_insert(now + Duration::from_millis(200));
                if now >= due {
                    s.due = None;
                    s.asked = Some(want.clone());
                    s.cancel.store(true, Ordering::Relaxed);
                    s.cancel = Arc::new(AtomicBool::new(false));
                    s.seq += 1;
                    s.busy = true;
                    let (seq, stop) = (s.seq, Arc::clone(&s.cancel));
                    self.bus.spawn(move || {
                        Msg::Searched(seq, search::search(&root, &want.0, want.1, &stop))
                    });
                } else {
                    ui.ctx().request_repaint_after(due - now);
                }
            }
        }
        self.search_results(ui);
    }

    fn search_results(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let s = &self.side.search;
        let Some(res) = &s.results else { return };
        // One entry per row on screen: a file, or a file and one of its matches.
        let mut rows = Vec::new();
        for (f, file) in res.files.iter().enumerate() {
            rows.push((f, None));
            if !s.folded.contains(&file.path) {
                rows.extend((0..file.matches.len()).map(|m| (f, Some(m))));
            }
        }
        let (mut go, mut fold) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            step::LINE,
            rows.len(),
            |ui, range| {
                for &(f, m) in &rows[range] {
                    let file = &res.files[f];
                    let (r, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), step::LINE),
                        Sense::click(),
                    );
                    let p = ui.painter();
                    if resp.hovered() || resp.has_focus() {
                        paint::round(p, r, step::CONTROL, paint::lift(t, 0.45));
                    }
                    let y = r.center().y;
                    if let Some(m) = m {
                        let m = &file.matches[m];
                        resp.widget_info(|| {
                            WidgetInfo::labeled(
                                Role::Button,
                                true,
                                format!("Line {}: {}", m.line, m.preview),
                            )
                        });
                        let n = p.layout_no_wrap(
                            m.line.to_string(),
                            style::ui_font(11.0),
                            color(t.fg_muted),
                        );
                        let x = r.left() + 26.0;
                        let nx = line_at(p, x, y, n);
                        let (a, b) = (
                            m.highlight.start.min(m.preview.len()),
                            m.highlight.end.min(m.preview.len()),
                        );
                        let mut job = egui::text::LayoutJob::default();
                        let plain = style::text_format(
                            style::ui_font(step::BODY),
                            color(t.fg_secondary),
                            false,
                            false,
                        );
                        let mut lit = style::text_format(
                            style::ui_font(step::BODY),
                            color(t.fg_primary),
                            true,
                            false,
                        );
                        lit.background = color(t.accent).gamma_multiply(0.32);
                        let room = r.right() - x - nx - 14.0;
                        // Where the match would be cut off, the line starts shortly before it.
                        let fits = (room / 6.6) as usize;
                        let from = if m.preview[..b].chars().count() > fits {
                            job.append("…", 0.0, plain.clone());
                            let mut near = m.preview[..a].char_indices().rev();
                            near.nth(9).map_or(0, |(i, _)| i)
                        } else {
                            0
                        };
                        job.append(&m.preview[from..a], 0.0, plain.clone());
                        job.append(&m.preview[a..b], 0.0, lit);
                        job.append(&m.preview[b..], 0.0, plain);
                        widgets::one_line(&mut job, room);
                        line_at(p, x + nx + 8.0, y, p.layout_job(job));
                        if resp.clicked() {
                            go = Some((file.path.clone(), m.line, m.column));
                        }
                    } else {
                        let name = file_name(&file.path);
                        resp.widget_info(|| WidgetInfo::labeled(Role::TreeItem, true, &name));
                        let c = if s.folded.contains(&file.path) {
                            icons::CHEVRON_RIGHT
                        } else {
                            icons::CHEVRON_DOWN
                        };
                        paint::icon(p, pos2(r.left() + 9.0, y), c, 13.0, color(t.fg_muted));
                        filetype::paint(p, pos2(r.left() + 27.0, y), 16.0, &name);
                        let n = p.layout_no_wrap(
                            file.matches.len().to_string(),
                            style::ui_font(11.0),
                            color(t.fg_secondary),
                        );
                        let pill = Rect::from_center_size(
                            pos2(r.right() - 10.0 - n.size().x / 2.0 - 4.0, y),
                            n.size() + vec2(12.0, 3.0),
                        );
                        paint::round(p, pill, 8.0, paint::lift(t, 0.8));
                        p.galley(pill.center() - n.size() / 2.0, n, Color32::WHITE);
                        let x = r.left() + 42.0;
                        line_at(
                            p,
                            x,
                            y,
                            elided(
                                p,
                                &name,
                                step::BODY,
                                600.0,
                                color(t.fg_primary),
                                pill.left() - x - 6.0,
                            ),
                        );
                        if resp
                            .on_hover_text(file.path.display().to_string())
                            .clicked()
                        {
                            fold = Some(file.path.clone());
                        }
                    }
                }
            },
        );
        if let Some(p) = fold {
            let f = &mut self.side.search.folded;
            if !f.remove(&p) {
                f.insert(p);
            }
        }
        if let Some((p, line, col)) = go {
            self.open(p, Some((line, col)));
        }
    }
}
