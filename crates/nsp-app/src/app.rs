//! The state of the window and everything that happens to it. Drawing lives in `chrome`,
//! `sidebar` and `dialogs`.
//!
//! The interface thread never touches a disk that could be slow. Work goes to other
//! threads and comes back as a [`Msg`]. Writes go through one queue, so they land in the
//! order they were asked for.

use crate::desktop::{self, Wishes};
use crate::dialogs::{Dialog, SettingsTab};
use crate::doc::{Doc, file_name};
use crate::editor::{Look, Marks};
use crate::images::Images;
use crate::instance;
use crate::paint;
use crate::palette::Palette;
use crate::sidebar::{Panel, Side};
use crate::style;
use eframe::egui::{self, Context, Key, Modifiers, Rect, Ui, ViewportCommand};
use nsp_core::blocks::CodeCache;
use nsp_core::commands::{self, CommandId};
use nsp_core::config::Config;
use nsp_core::drafts::{Draft, DraftStore};
use nsp_core::error::{ErrorCode, NspError, NspResult};
use nsp_core::files::{self, DiskStamp, Expect, LoadedFile, Saved};
use nsp_core::fsops::{self, Entry};
use nsp_core::markdown::{Rendered, Stats};
use nsp_core::recent::Recent;
use nsp_core::session::{Session, SessionTab, ViewMode};
use nsp_core::theme::{self, Theme};
use nsp_core::watcher::FolderWatcher;
use nsp_core::worker::Worker;
use nsp_core::{export, find, highlight, language, markdown, search};
use regex::Regex;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const NAME: &str = "Notepad Super Plus";
const RENDER_DELAY: Duration = Duration::from_millis(90);
const CONFIG_DELAY: Duration = Duration::from_millis(400);
const SESSION_DELAY: Duration = Duration::from_millis(600);
const DRAFT_DELAY: Duration = Duration::from_secs(2);
const TOAST: Duration = Duration::from_secs(6);
/// Above this, searching the text moves off the interface thread.
const FIND_INLINE: usize = 400_000;
const FIND_LIMIT: usize = 20_000;

pub enum Msg {
    Opened(Vec<Opened>),
    Saved {
        doc: u64,
        state: u64,
        result: NspResult<Saved>,
    },
    Listed(PathBuf, NspResult<Vec<Entry>>),
    /// Something changed in a watched folder.
    Changed(Vec<PathBuf>),
    OnDisk(u64, NspResult<LoadedFile>),
    Highlight(highlight::Output),
    Rendered {
        doc: u64,
        revision: u64,
        took: Duration,
        stats: Stats,
        result: Option<Arc<Rendered>>,
    },
    Searched(u64, NspResult<Option<search::Results>>),
    Found(u64, u64, Vec<Range<usize>>),
    Picked(Pick, Vec<PathBuf>),
    FileOp(NspResult<FileOp>),
    Exported(NspResult<PathBuf>),
    /// Another start of the app handed over its files.
    Arrived(Vec<PathBuf>),
    Font(String, Option<(Vec<u8>, u32)>),
    FontList(Vec<String>),
    AllFiles(Vec<PathBuf>),
    /// The system wants the app to quit, and something is unsaved.
    #[cfg(target_os = "macos")]
    Quit,
}

pub struct Opened {
    pub path: PathBuf,
    pub result: NspResult<LoadedFile>,
    /// Line and column, both from 1.
    pub at: Option<(usize, usize)>,
    pub draft: Option<(String, Draft)>,
    /// Restored at the start rather than asked for.
    pub quiet: bool,
    pub focus: bool,
}

#[derive(Clone)]
pub enum Pick {
    Open,
    Folder,
    SaveAs(u64),
    Export(u64, Format),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Html,
    Markdown,
    Text,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Markdown => "md",
            Self::Text => "txt",
        }
    }
}

pub enum FileOp {
    Created(PathBuf, bool),
    Renamed(PathBuf, PathBuf),
    Trashed(PathBuf),
    Duplicated(PathBuf),
}

/// A handle other threads use to report back.
#[derive(Clone)]
pub struct Bus {
    tx: Sender<Msg>,
    ctx: Context,
}

impl Bus {
    pub fn send(&self, m: Msg) {
        // Fails only while the app is closing.
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }

    pub fn spawn(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let bus = self.clone();
        let run = move || bus.send(f());
        if let Err(e) = std::thread::Builder::new().name("work".into()).spawn(run) {
            tracing::error!("couldn't start a thread: {e}");
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// Runs disk writes one after another.
struct Io {
    tx: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Io {
    fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("writes".into())
            .spawn(move || rx.into_iter().for_each(|job| job()))
            .inspect_err(|e| tracing::error!("couldn't start the writer: {e}"))
            .ok();
        Self {
            tx: Some(tx),
            thread,
        }
    }

    fn push(&self, job: impl FnOnce() + Send + 'static) {
        let Some(tx) = &self.tx else { return };
        // Without the thread, writing slowly is better than not writing.
        if let Err(job) = tx.send(Box::new(job)) {
            (job.0)();
        }
    }

    fn finish(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct RenderJob {
    doc: u64,
    revision: u64,
    rope: ropey::Rope,
    markdown: bool,
}

struct FindJob {
    doc: u64,
    seq: u64,
    rope: ropey::Rope,
    re: Regex,
}

#[derive(Default)]
pub struct Finder {
    pub open: bool,
    pub replace: bool,
    pub query: String,
    pub with: String,
    pub opts: search::Options,
    pub matches: Vec<Range<usize>>,
    pub current: Option<usize>,
    pub error: Option<String>,
    pub focus: bool,
    re: Option<Regex>,
    /// What the matches belong to: document, revision, pattern.
    key: Option<(u64, u64, String, search::Options)>,
    seq: u64,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub until: Instant,
}

pub struct Options {
    pub data_dir: PathBuf,
    /// Files and at most one folder to open.
    pub paths: Vec<PathBuf>,
    pub listener: Option<interprocess::local_socket::Listener>,
    /// There is no earlier window whose place could be used again.
    pub first_start: bool,
    /// The window can show what is behind it.
    pub sees_desktop: bool,
    /// When the program started, and the file to write the startup time to.
    pub bench: Option<(Instant, PathBuf)>,
}

pub struct NspApp {
    pub ctx: Context,
    pub bus: Bus,
    rx: Receiver<Msg>,
    io: Io,
    pub data_dir: PathBuf,
    pub docs: Vec<Doc>,
    pub active: usize,
    next_id: u64,
    untitled: u32,
    pub config: Config,
    config_saved: Config,
    config_due: Option<Instant>,
    session_saved: Session,
    session_due: Instant,
    pub recent: Recent,
    drafts: Arc<DraftStore>,
    drafts_due: Instant,
    pub theme: &'static Theme,
    /// The theme and the kind of motion the toolkit was last set up for.
    styled: Option<(&'static str, bool)>,
    engine: Option<nsp_glass::Glass>,
    pub mode: ViewMode,
    pub side: Side,
    /// The names in the open folder, as of the last time someone looked for one.
    pub all_files: Arc<Vec<PathBuf>>,
    wishes: Wishes,
    /// The window was made so that the desktop can show through it.
    sees_desktop: bool,
    /// What was last asked of the system: whether to blur, and in which tone.
    blurred: Option<(bool, bool)>,
    pub images: Images,
    pub finder: Finder,
    pub dialog: Option<Dialog>,
    pub status: String,
    pub toast: Option<Toast>,
    pub focus_editor: bool,
    /// Set when closing the window should close it.
    leaving: bool,
    pub quit_after_saves: bool,
    picks: Vec<Pick>,
    watcher: Option<FolderWatcher>,
    highlighter: Option<Worker<highlight::Request>>,
    renderer: Option<Worker<RenderJob>>,
    matcher: Option<Worker<FindJob>>,
    /// The document the highlighter was last asked about.
    coloured: u64,
    render_due: Option<Instant>,
    render_took: Duration,
    title: String,
    /// The light and the dark logo, each read when it is first shown.
    logos: [Option<egui::TextureHandle>; 2],
    /// The one that is worn.
    pub logo: Option<egui::TextureHandle>,
    /// The same for the title bar.
    pub mark: Option<egui::TextureHandle>,
    /// Whether that is the dark one, once the system was told.
    worn: Option<bool>,
    /// Whether the corners were last made for a window that fills the screen.
    rounded: Option<bool>,
    pub fonts: Vec<String>,
    font_loaded: String,
    /// Restoring is over, so the session may be written.
    settled: bool,
    first_start: bool,
    bench: Option<(Instant, PathBuf)>,
    /// When the parts of the start were over, for the same purpose.
    phases: String,
}

/// A picture that comes with the app.
fn picture(ctx: &Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(png).ok()?;
    let img = img.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let img = egui::ColorImage::from_rgba_unmultiplied(size, &img);
    let opts = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    Some(ctx.load_texture(name, img, opts))
}

/// The engine for real glass, where there is a graphics card. `NSP_GLASS=on` and `off`
/// decide it by hand.
fn glass(cc: &eframe::CreationContext<'_>) -> Option<nsp_glass::Glass> {
    #[cfg(not(any(windows, target_os = "macos")))]
    let able = nsp_glass::Glass::supported(cc.gl.as_ref()?);
    #[cfg(any(windows, target_os = "macos"))]
    let able = nsp_glass::Glass::supported(cc.wgpu_render_state.as_ref()?);
    let on = match std::env::var("NSP_GLASS").as_deref() {
        Ok("on") => true,
        Ok("off") => false,
        _ => able
            .inspect_err(|e| tracing::info!("glass is painted: {e}"))
            .is_ok(),
    };
    on.then(nsp_glass::Glass::default)
}

/// A path for reading, with `~` for the home folder where people write it like that.
fn short(path: &Path) -> String {
    if !cfg!(windows)
        && let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

impl NspApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Options) -> Self {
        let ctx = &cc.egui_ctx;
        let window = opts.bench.as_ref().map_or(String::new(), |(start, _)| {
            format!(" window {}", start.elapsed().as_millis())
        });
        let (tx, rx) = channel();
        let bus = Bus {
            tx,
            ctx: ctx.clone(),
        };
        let data_dir = opts.data_dir;
        let config = Config::load(&data_dir);
        let session = Session::load(&data_dir);
        ctx.set_fonts(style::fonts(None));
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        ctx.set_zoom_factor(config.zoom_factor());
        let first = opts.listener.is_some();
        if let Some(l) = opts.listener {
            let bus = bus.clone();
            instance::serve(l, move |paths| bus.send(Msg::Arrived(paths)));
        }
        #[cfg(target_os = "macos")]
        {
            let bus = bus.clone();
            crate::macos::listen(move |ask| {
                bus.send(match ask {
                    crate::macos::Ask::Open(paths) => Msg::Arrived(paths),
                    crate::macos::Ask::Quit => Msg::Quit,
                });
            });
        }
        let b = bus.clone();
        let watcher = FolderWatcher::new(move |paths| b.send(Msg::Changed(paths)))
            .inspect_err(|e| tracing::warn!("changes on disk won't be noticed: {e}"))
            .ok();
        let b = bus.clone();
        let highlighter = highlight::spawn(move |o| b.send(Msg::Highlight(o)))
            .inspect_err(|e| tracing::error!("no syntax colours: {e}"))
            .ok();
        let b = bus.clone();
        let mut cache = CodeCache::default();
        let renderer = Worker::spawn("render", move |job: RenderJob, _| {
            let start = Instant::now();
            let text = job.rope.to_string();
            let result = job
                .markdown
                .then(|| Arc::new(markdown::render(&text, &mut cache)));
            let stats = result
                .as_ref()
                .map_or_else(|| Stats::of(&text), |r| r.stats);
            b.send(Msg::Rendered {
                doc: job.doc,
                revision: job.revision,
                took: start.elapsed(),
                stats,
                result,
            });
        })
        .inspect_err(|e| tracing::error!("no preview: {e}"))
        .ok();
        let b = bus.clone();
        let matcher = Worker::spawn("find", move |job: FindJob, stop| {
            let m = find::find_all(&job.rope, &job.re, FIND_LIMIT, || stop.raised());
            b.send(Msg::Found(job.doc, job.seq, m));
        })
        .ok();
        let now = Instant::now();
        let mut app = Self {
            ctx: ctx.clone(),
            rx,
            io: Io::new(),
            docs: Vec::new(),
            active: 0,
            next_id: 1,
            coloured: 0,
            untitled: 0,
            theme: theme::resolve(&config.theme, true),
            styled: None,
            engine: glass(cc),
            mode: session.view_mode,
            side: Side::default(),
            all_files: Arc::default(),
            wishes: desktop::wishes(),
            sees_desktop: opts.sees_desktop,
            blurred: None,
            images: Images::default(),
            finder: Finder::default(),
            dialog: None,
            status: "Ready".into(),
            toast: None,
            focus_editor: true,
            leaving: false,
            quit_after_saves: false,
            picks: Vec::new(),
            watcher,
            highlighter,
            renderer,
            matcher,
            render_due: None,
            render_took: Duration::ZERO,
            title: String::new(),
            logos: [None, None],
            logo: None,
            mark: None,
            worn: None,
            rounded: None,
            fonts: vec![style::CASCADIA.into(), style::JETBRAINS.into()],
            font_loaded: style::CASCADIA.into(),
            recent: Recent::load(&data_dir),
            drafts: Arc::new(DraftStore::new(&data_dir)),
            drafts_due: now,
            config_saved: config.clone(),
            config_due: None,
            session_saved: session.clone(),
            session_due: now,
            config,
            data_dir,
            settled: false,
            first_start: opts.first_start,
            bench: opts.bench,
            phases: window,
            bus,
        };
        app.restore(session, opts.paths, first);
        app.load_font();
        app
    }

    // ---- Opening ----

    fn restore(&mut self, session: Session, paths: Vec<PathBuf>, drafts: bool) {
        let (dirs, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        if let Some(root) = dirs.into_iter().next().or(session.workspace) {
            self.open_folder(root);
        }
        let store = Arc::clone(&self.drafts);
        self.bus.spawn(move || {
            // Only the first window may adopt recovery copies: the others' owner is alive.
            let mut drafts = if drafts { store.load_all() } else { Vec::new() };
            let mut out = Vec::new();
            for (i, tab) in session.tabs.into_iter().enumerate() {
                let known = drafts
                    .iter()
                    .position(|d| d.1.path.as_ref() == Some(&tab.path));
                out.push(Opened {
                    result: files::read(&tab.path),
                    at: Some((tab.line, tab.column)),
                    draft: known.map(|i| drafts.remove(i)),
                    quiet: true,
                    focus: session.active == Some(i),
                    path: tab.path,
                });
            }
            for (key, d) in drafts {
                let path = d.path.clone().unwrap_or_default();
                let result = if d.path.is_some() {
                    files::read(&path)
                } else {
                    Err(NspError::new(ErrorCode::NotFound, "never saved"))
                };
                out.push(Opened {
                    path,
                    result,
                    at: None,
                    draft: Some((key, d)),
                    quiet: true,
                    focus: false,
                });
            }
            for path in files {
                out.push(Opened {
                    result: files::read(&path),
                    path,
                    at: None,
                    draft: None,
                    quiet: false,
                    focus: true,
                });
            }
            Msg::Opened(out)
        });
    }

    pub fn open(&mut self, path: PathBuf, at: Option<(usize, usize)>) {
        self.side.close_drawer();
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_ref() == Some(&path))
        {
            self.activate(i);
            self.go_to(at);
            return;
        }
        self.bus.spawn(move || {
            Msg::Opened(vec![Opened {
                result: files::read(&path),
                path,
                at,
                draft: None,
                quiet: false,
                focus: true,
            }])
        });
    }

    pub fn open_any(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if p.is_dir() {
                self.open_folder(p);
            } else {
                self.open(p, None);
            }
        }
    }

    pub fn open_folder(&mut self, root: PathBuf) {
        self.side.open_root(root.clone());
        self.list(root);
    }

    pub fn close_folder(&mut self) {
        self.side.close_root();
    }

    pub fn list(&self, dir: PathBuf) {
        self.bus.spawn(move || {
            let r = fsops::list_dir(&dir);
            Msg::Listed(dir, r)
        });
    }

    fn go_to(&mut self, at: Option<(usize, usize)>) {
        let (Some((line, col)), Some(d)) = (at, self.docs.get_mut(self.active)) else {
            return;
        };
        let line = line.clamp(1, d.buf.len_lines()) - 1;
        let pos = d.buf.position(line, col.max(1) - 1);
        d.buf.select_one(nsp_core::buffer::Selection::caret(pos));
        d.view.reveal_caret(true);
        self.focus_editor = true;
        if self.mode == ViewMode::Preview {
            d.preview.scroll_to_line(line as f32);
        }
    }

    pub fn go_to_line(&mut self, line: usize, column: usize) {
        self.go_to(Some((line, column)));
    }

    fn opened(&mut self, list: Vec<Opened>) {
        let mut focus = None;
        for o in list {
            match o.result {
                Ok(file) => {
                    let known = self
                        .docs
                        .iter()
                        .position(|d| d.path.as_ref() == Some(&file.path));
                    let i = known.unwrap_or_else(|| {
                        let path = file.path.clone();
                        let doc = Doc::opened(self.fresh_id(), file);
                        if !o.quiet {
                            self.remember(&path);
                            self.status = format!("Opened {}", short(&path));
                        }
                        self.insert(doc, o.quiet)
                    });
                    let d = &mut self.docs[i];
                    if d.lossy && known.is_none() && !o.quiet {
                        self.status = format!("{} is not plain text and opened read only", d.title);
                    }
                    if let Some((line, col)) = o.at {
                        let line = line.clamp(1, d.buf.len_lines()) - 1;
                        let pos = d.buf.position(line, col.max(1) - 1);
                        d.buf.select_one(nsp_core::buffer::Selection::caret(pos));
                        d.view.reveal_caret(true);
                    }
                    if let Some((key, draft)) = o.draft {
                        if *d.buf.rope() != draft.text {
                            d.buf.replace_all(&draft.text);
                            self.status = "Restored unsaved changes from last time".into();
                            if draft.stamp.is_some() && draft.stamp != d.stamp {
                                // Someone else changed the file since. Keep the old stamp, so
                                // this is still known after another crash.
                                d.conflict = true;
                                d.stamp = draft.stamp;
                            }
                        }
                        d.draft_key = key;
                        d.drafted = Some(d.buf.state());
                    }
                    if o.focus {
                        focus = Some(self.docs[i].id);
                    }
                }
                Err(_) if o.draft.is_some() => {
                    let Some((key, draft)) = o.draft else {
                        continue;
                    };
                    let mut d = Doc::untitled(self.fresh_id(), draft.title, &draft.text);
                    d.path = draft.path;
                    d.buf.mark_unsaved();
                    d.draft_key = key;
                    d.drafted = Some(d.buf.state());
                    self.status = "Restored unsaved changes from last time".into();
                    focus.get_or_insert(d.id);
                    self.insert(d, true);
                }
                Err(e) => {
                    if !o.quiet {
                        if e.code == ErrorCode::NotFound {
                            self.recent.remove(&o.path);
                            self.save_recent();
                        }
                        self.fail(&e);
                    }
                }
            }
        }
        if let Some(i) = focus.and_then(|id| self.index(id)) {
            self.activate(i);
        }
        self.settled = true;
    }

    fn insert(&mut self, doc: Doc, quiet: bool) -> usize {
        // The empty page a new window starts with makes way for the first real file.
        if !quiet && self.docs.get(self.active).is_some_and(Doc::is_blank) {
            self.docs[self.active] = doc;
            return self.active;
        }
        self.docs.push(doc);
        self.docs.len() - 1
    }

    fn fresh_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn index(&self, id: u64) -> Option<usize> {
        self.docs.iter().position(|d| d.id == id)
    }

    fn doc_mut(&mut self, id: u64) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    pub fn current(&self) -> Option<&Doc> {
        self.docs.get(self.active)
    }

    pub fn activate(&mut self, i: usize) {
        if i < self.docs.len() {
            self.active = i;
            self.focus_editor = true;
            self.side.scroll_to_tab = true;
        }
    }

    pub fn new_file(&mut self) {
        self.untitled += 1;
        let title = format!("Untitled-{}.md", self.untitled);
        let doc = Doc::untitled(self.fresh_id(), title, "");
        self.docs.push(doc);
        self.activate(self.docs.len() - 1);
        if self.mode == ViewMode::Preview {
            self.mode = ViewMode::Source;
        }
    }

    // ---- Saying things ----

    pub fn fail(&mut self, e: &NspError) {
        tracing::warn!(code = e.code.as_str(), path = ?e.path, "{}", e.message);
        self.status.clone_from(&e.message);
        self.toast = Some(Toast {
            text: e.message.clone(),
            error: true,
            until: Instant::now() + TOAST,
        });
    }

    fn remember(&mut self, path: &Path) {
        self.recent.push(path);
        self.save_recent();
    }

    pub fn save_recent(&self) {
        let (recent, dir) = (self.recent.clone(), self.data_dir.clone());
        self.io.push(move || {
            if let Err(e) = recent.save(&dir) {
                tracing::warn!("couldn't save the recent files: {e}");
            }
        });
    }

    // ---- Saving ----

    pub fn save(&mut self, id: u64) {
        let Some(d) = self.doc_mut(id) else { return };
        if d.conflict {
            // The banner offers both ways out. Saving must not pick one silently.
            d.close_after_save = false;
            self.quit_after_saves = false;
            let i = self.index(id).unwrap_or(0);
            self.activate(i);
            self.status = "This file changed on disk. Choose which version to keep.".into();
            return;
        }
        if d.path.is_none() || d.lossy {
            self.picks.push(Pick::SaveAs(id));
            return;
        }
        let expect = d.stamp.map_or(Expect::Anything, Expect::Unchanged);
        self.write(id, None, expect);
    }

    /// Saves over whatever is on disk, which the user has just agreed to.
    pub fn save_over(&mut self, id: u64) {
        if let Some(d) = self.doc_mut(id) {
            d.conflict = false;
            self.write(id, None, Expect::Anything);
        }
    }

    pub fn save_as(&mut self, id: u64) {
        self.picks.push(Pick::SaveAs(id));
    }

    fn write(&mut self, id: u64, to: Option<PathBuf>, expect: Expect) {
        let bus = self.bus.clone();
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else {
            return;
        };
        if d.saving {
            // A new place that was picked must not be forgotten for a plain save.
            if to.is_some() || !matches!(d.next_save, Some((Some(_), _))) {
                d.next_save = Some((to, expect));
            }
            return;
        }
        let Some(path) = to.or_else(|| d.path.clone()) else {
            return;
        };
        d.saving = true;
        let (rope, state) = (d.buf.rope().clone(), d.buf.state());
        let (encoding, eol) = (d.encoding, d.eol);
        self.io.push(move || {
            let result = files::save(&path, &rope.to_string(), encoding, eol, expect);
            bus.send(Msg::Saved {
                doc: id,
                state,
                result,
            });
        });
    }

    fn saved(&mut self, id: u64, state: u64, result: NspResult<Saved>) {
        let Some(d) = self.doc_mut(id) else { return };
        d.saving = false;
        let next = d.next_save.take();
        match result {
            Ok(s) => {
                let renamed = d.path.as_ref() != Some(&s.path);
                d.title = file_name(&s.path);
                d.path = Some(s.path.clone());
                d.stamp = Some(s.stamp);
                d.readonly = false;
                d.lossy = false;
                d.conflict = false;
                d.buf.mark_saved(state);
                if renamed {
                    d.sent = None;
                    d.view.forget_highlighting(&d.buf);
                }
                let (dirty, close) = (d.is_dirty(), d.close_after_save);
                self.status = format!("Saved {}", short(&s.path));
                self.remember(&s.path);
                if !dirty {
                    self.drop_draft(id);
                }
                match next {
                    Some((Some(to), expect)) => self.write(id, Some(to), expect),
                    Some(_) if dirty => self.save(id),
                    _ if dirty => {
                        // Typed in since. Whatever was to follow the save has to wait.
                        self.quit_after_saves = false;
                        if let Some(d) = self.doc_mut(id) {
                            d.close_after_save = false;
                        }
                    }
                    _ if close => self.drop_doc(id),
                    _ => {}
                }
            }
            Err(e) => {
                d.close_after_save = false;
                d.conflict |= e.code == ErrorCode::Conflict;
                self.quit_after_saves = false;
                match e.code {
                    ErrorCode::Conflict => {
                        self.status = e.message;
                        if let Some(i) = self.index(id) {
                            self.activate(i);
                        }
                    }
                    ErrorCode::Encoding => self.dialog = Some(Dialog::Encoding(id, e.message)),
                    _ => self.fail(&e),
                }
                if let Some((Some(to), expect)) = next {
                    self.write(id, Some(to), expect);
                }
            }
        }
    }

    fn drop_draft(&mut self, id: u64) {
        let drafts = Arc::clone(&self.drafts);
        if let Some(d) = self.doc_mut(id)
            && d.drafted.take().is_some()
        {
            let key = d.draft_key.clone();
            self.io.push(move || drafts.remove(&key));
        }
    }

    // ---- Closing ----

    pub fn close(&mut self, id: u64) {
        let Some(d) = self.doc_mut(id) else { return };
        if d.is_dirty() {
            self.dialog = Some(Dialog::Close(id));
        } else if d.saving {
            d.close_after_save = true;
        } else {
            self.drop_doc(id);
        }
    }

    /// Closes without asking. The recovery copy goes with it.
    pub fn drop_doc(&mut self, id: u64) {
        let Some(i) = self.index(id) else { return };
        let d = self.docs.remove(i);
        if d.drafted.is_some() {
            let drafts = Arc::clone(&self.drafts);
            self.io.push(move || drafts.remove(&d.draft_key));
        }
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.focus_editor = true;
    }

    pub fn quit_saving_all(&mut self) {
        self.quit_after_saves = true;
        let ids: Vec<_> = self
            .docs
            .iter()
            .filter(|d| d.is_dirty())
            .map(|d| d.id)
            .collect();
        for id in ids {
            self.save(id);
        }
    }

    pub fn quit_discarding(&mut self) {
        let ids: Vec<_> = self
            .docs
            .iter()
            .filter(|d| d.drafted.is_some())
            .map(|d| d.id)
            .collect();
        // Everything stays in the session, only the unsaved text goes.
        for id in ids {
            self.drop_draft(id);
        }
        self.leaving = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn watch_for_quit(&mut self) {
        let asked = self.ctx.input(|i| i.viewport().close_requested());
        let dirty = self.docs.iter().any(Doc::is_dirty);
        let busy = self.docs.iter().any(|d| d.saving);
        #[cfg(target_os = "macos")]
        crate::macos::set_unsaved(dirty || busy);
        if self.quit_after_saves && !dirty && !busy && !self.leaving {
            self.leaving = true;
            self.ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if asked && !self.leaving {
            if dirty {
                self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Quit);
            } else if busy {
                self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.quit_after_saves = true;
            }
        }
    }

    // ---- Changes on disk ----

    fn changed(&mut self, paths: &[PathBuf]) {
        for d in &self.docs {
            let Some(path) = d.path.clone().filter(|p| paths.contains(p)) else {
                continue;
            };
            let (id, stamp, bus) = (d.id, d.stamp, self.bus.clone());
            if d.saving {
                continue;
            }
            // Editors replace a file in two steps. Look again shortly, not in between.
            let look = move || {
                std::thread::sleep(Duration::from_millis(80));
                if DiskStamp::of(&path) != stamp || stamp.is_none() {
                    bus.send(Msg::OnDisk(id, files::read(&path)));
                }
            };
            let _ = std::thread::Builder::new()
                .name("reload".into())
                .spawn(look);
        }
        let dirs: BTreeSet<_> = paths
            .iter()
            .flat_map(|p| [Some(p.as_path()), p.parent()])
            .flatten()
            .filter(|d| self.side.is_open(d))
            .map(Path::to_owned)
            .collect();
        for d in dirs {
            self.list(d);
        }
    }

    fn on_disk(&mut self, id: u64, result: NspResult<LoadedFile>) {
        let Some(d) = self.doc_mut(id) else { return };
        match result {
            // Our own save, or a change that has been dealt with.
            Ok(f) if d.stamp == Some(f.stamp) || d.saving => {}
            Ok(f) => {
                let same = d.buf.rope() == &f.text;
                if same || !d.is_dirty() {
                    let title = d.title.clone();
                    if same {
                        d.stamp = Some(f.stamp);
                        d.buf.mark_saved(d.buf.state());
                    } else {
                        d.reload(f);
                        self.status = format!("Reloaded {title}, which changed on disk");
                    }
                } else {
                    d.conflict = true;
                }
            }
            Err(e) if e.code == ErrorCode::NotFound => {
                if d.stamp.take().is_some() {
                    d.buf.mark_unsaved();
                    let title = d.title.clone();
                    self.status = format!("{title} was deleted on disk. It is kept open here.");
                }
            }
            Err(e) => tracing::warn!("couldn't reload a changed file: {e}"),
        }
    }

    /// Drops the changes here in favour of the file.
    pub fn take_disk_version(&mut self, id: u64) {
        let Some(path) = self.doc_mut(id).and_then(|d| d.path.clone()) else {
            return;
        };
        match files::read(&path) {
            Ok(f) => {
                if let Some(d) = self.doc_mut(id) {
                    d.reload(f);
                }
                self.status = "Reloaded from disk. Undo brings your version back.".into();
            }
            Err(e) => self.fail(&e),
        }
    }

    pub fn file_op(&self, op: impl FnOnce() -> NspResult<FileOp> + Send + 'static) {
        self.bus.spawn(move || Msg::FileOp(op()));
    }

    fn file_op_done(&mut self, op: FileOp) {
        match op {
            FileOp::Created(p, dir) => {
                self.status = format!("Created {}", file_name(&p));
                if !dir {
                    self.open(p, None);
                }
            }
            FileOp::Duplicated(p) => self.status = format!("Created {}", file_name(&p)),
            FileOp::Renamed(from, to) => {
                self.status = format!("Renamed to {}", file_name(&to));
                for d in &mut self.docs {
                    let rest = d.path.as_ref().and_then(|p| p.strip_prefix(&from).ok());
                    if let Some(rest) = rest {
                        let new = if rest.as_os_str().is_empty() {
                            to.clone()
                        } else {
                            to.join(rest)
                        };
                        d.title = file_name(&new);
                        d.path = Some(new);
                        // No state has this number, so the recovery copy is written again.
                        d.drafted = d.drafted.map(|_| u64::MAX);
                        d.sent = None;
                        d.view.forget_highlighting(&d.buf);
                    }
                }
                self.side.renamed(&from, &to);
            }
            FileOp::Trashed(p) => {
                self.status = format!("Moved {} to the trash", file_name(&p));
                for d in &mut self.docs {
                    if d.path.as_ref().is_some_and(|x| x.starts_with(&p)) {
                        d.stamp = None;
                        d.buf.mark_unsaved();
                    }
                }
            }
        }
        for d in self.side.dirs() {
            self.list(d);
        }
    }

    // ---- Finding ----

    pub fn show_finder(&mut self, replace: bool) {
        if self.mode == ViewMode::Preview {
            self.mode = ViewMode::Source;
        }
        self.finder.open = true;
        self.finder.replace |= replace;
        self.finder.focus = true;
        self.focus_editor = false;
        if let Some(d) = self.docs.get(self.active) {
            let s = d.buf.primary();
            let text = d.buf.text(s.range());
            if !text.is_empty() && !text.contains('\n') && text.len() < 200 {
                self.finder.query = text;
            }
        }
    }

    fn refresh_matches(&mut self) {
        let f = &mut self.finder;
        let Some(d) = self.docs.get(self.active).filter(|_| f.open) else {
            f.matches.clear();
            f.key = None;
            return;
        };
        let key = (d.id, d.buf.revision(), f.query.clone(), f.opts);
        if f.key.as_ref() == Some(&key) {
            return;
        }
        f.seq += 1;
        f.error = None;
        f.re = None;
        if f.query.is_empty() {
            f.matches.clear();
        } else {
            match search::matcher(&f.query, f.opts) {
                Ok(re) => f.re = Some(re),
                Err(e) => {
                    f.matches.clear();
                    f.error = Some(e.message);
                }
            }
        }
        f.key = Some(key);
        if let Some(re) = &f.re {
            if d.buf.len_chars() < FIND_INLINE {
                f.matches = find::find_all(d.buf.rope(), re, FIND_LIMIT, || false);
            } else if let Some(w) = &self.matcher {
                w.submit(FindJob {
                    doc: d.id,
                    seq: f.seq,
                    rope: d.buf.rope().clone(),
                    re: re.clone(),
                });
            }
        }
        self.mark_current();
    }

    fn mark_current(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let s = d.buf.primary().range();
        let f = &mut self.finder;
        f.current = f.matches.binary_search_by(|m| m.start.cmp(&s.start)).ok();
        f.current = f.current.filter(|&i| f.matches[i] == s);
    }

    pub fn find_step(&mut self, back: bool) {
        self.refresh_matches();
        let Some(re) = self.finder.re.clone() else {
            return;
        };
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let s = d.buf.primary();
        let hit = if back {
            find::previous(d.buf.rope(), &re, s.start())
        } else {
            find::next(d.buf.rope(), &re, s.end())
        };
        if let Some(m) = hit {
            d.buf
                .select_one(nsp_core::buffer::Selection::new(m.start, m.end));
            d.view.reveal_caret(true);
        }
        self.mark_current();
    }

    pub fn replace(&mut self, all: bool) {
        self.refresh_matches();
        self.mark_current();
        let Some(re) = self.finder.re.clone() else {
            return;
        };
        let Some(d) = self.docs.get_mut(self.active).filter(|d| !d.lossy) else {
            return;
        };
        let within = if all {
            0..d.buf.len_chars()
        } else if let Some(i) = self.finder.current {
            self.finder.matches[i].clone()
        } else {
            self.find_step(false);
            return;
        };
        let expand = self.finder.opts.regex;
        let edits =
            find::replacements(d.buf.rope(), &re, &self.finder.with, expand, within.clone());
        let n = edits.len();
        d.buf.replace_ranges(edits);
        if all {
            let s = if n == 1 { "" } else { "s" };
            self.status = format!("Replaced {n} occurrence{s}");
        } else {
            let after = d.buf.primary().end().max(within.start);
            d.buf.select_one(nsp_core::buffer::Selection::caret(
                after.min(d.buf.len_chars()),
            ));
            self.find_step(false);
        }
    }

    // ---- Commands ----

    pub fn run(&mut self, c: CommandId) {
        let id = self.current().map(|d| d.id);
        match c {
            CommandId::NewFile => self.new_file(),
            CommandId::OpenFile => self.picks.push(Pick::Open),
            CommandId::OpenFolder => self.picks.push(Pick::Folder),
            CommandId::Save => id.into_iter().for_each(|id| self.save(id)),
            CommandId::SaveAs => id.into_iter().for_each(|id| self.save_as(id)),
            CommandId::CloseFile => id.into_iter().for_each(|id| self.close(id)),
            CommandId::Export if id.is_some() => self.dialog = Some(Dialog::Export(Format::Html)),
            CommandId::Find if id.is_some() => self.show_finder(false),
            CommandId::Replace if id.is_some() => self.show_finder(true),
            CommandId::GoToLine if id.is_some() => self.dialog = Some(Dialog::GoTo(String::new())),
            CommandId::Export | CommandId::Find | CommandId::Replace | CommandId::GoToLine => {
                self.status = "Open a file first".into();
            }
            CommandId::ToggleWordWrap => {
                self.config.word_wrap = !self.config.word_wrap;
                let on = if self.config.word_wrap { "on" } else { "off" };
                self.status = format!("Word wrap {on}");
            }
            CommandId::FoldAll => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.view.fold_all(&mut d.buf);
                }
            }
            CommandId::UnfoldAll => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.view.unfold_all();
                }
            }
            CommandId::TogglePalette => {
                self.dialog = match self.dialog {
                    Some(Dialog::Palette(_)) => None,
                    _ => Some(Dialog::Palette(Palette::commands())),
                };
            }
            CommandId::GoToFile => {
                let open = matches!(&self.dialog, Some(Dialog::Palette(p)) if p.finds_files());
                self.dialog = (!open).then(|| Dialog::Palette(Palette::files()));
                self.list_all_files();
            }
            CommandId::ViewSource => self.set_mode(ViewMode::Source),
            CommandId::ViewPreview => self.set_mode(ViewMode::Preview),
            CommandId::ViewSplit => self.set_mode(ViewMode::Split),
            CommandId::ToggleSidebar => self.side.set_shown(!self.side.is_shown()),
            CommandId::CycleTheme => {
                let next = theme::next(self.theme);
                self.config.theme = next.id.into();
                self.status = format!("Theme: {}", next.name);
            }
            CommandId::ShowExplorer => self.side.show(Panel::Explorer),
            CommandId::ShowOutline => self.side.show(Panel::Outline),
            CommandId::ShowSearch => {
                self.side.show(Panel::Search);
                self.focus_editor &= !self.side.search.focus;
            }
            CommandId::ZoomIn => self.zoom(self.config.zoom + 1),
            CommandId::ZoomOut => self.zoom(self.config.zoom - 1),
            CommandId::ZoomReset => self.zoom(0),
            CommandId::Settings => self.show_settings(SettingsTab::Appearance),
            CommandId::About => self.show_settings(SettingsTab::About),
        }
    }

    pub fn show_settings(&mut self, tab: SettingsTab) {
        self.dialog = Some(Dialog::Settings(tab));
        if self.fonts.len() <= 2 {
            self.bus.spawn(|| Msg::FontList(style::installed()));
        }
    }

    pub fn set_mode(&mut self, m: ViewMode) {
        if m != ViewMode::Source && self.current().is_some_and(|d| !d.is_markdown()) {
            self.status = "Only Markdown files have a preview".into();
            return;
        }
        if let Some(d) = self.docs.get_mut(self.active) {
            // Carry the place over to the pane that is about to appear.
            match (self.mode, m) {
                (ViewMode::Source, ViewMode::Preview | ViewMode::Split) => {
                    d.preview.scroll_to_line(d.view.top_line());
                }
                (ViewMode::Preview, ViewMode::Source | ViewMode::Split) => {
                    d.view.scroll_to_line(d.preview.top_line());
                }
                _ => {}
            }
        }
        self.mode = m;
        self.focus_editor = true;
    }

    /// The mode in use for the current document.
    pub fn shown_mode(&self) -> ViewMode {
        if self.current().is_some_and(|d| !d.is_markdown()) {
            ViewMode::Source
        } else {
            self.mode
        }
    }

    fn zoom(&mut self, step: i32) {
        self.config.zoom = step.clamp(-4, 8);
        self.ctx.set_zoom_factor(self.config.zoom_factor());
        self.status = format!("Zoom {}%", 100 + self.config.zoom * 10);
    }

    fn keys(&mut self) {
        let modal = self
            .dialog
            .as_ref()
            .is_some_and(|d| !matches!(d, Dialog::Palette(_)));
        let mut hits = Vec::new();
        let mut step = 0;
        self.ctx.input_mut(|i| {
            let named = |k: Key| -> Option<String> {
                Some(match k {
                    Key::Equals | Key::Plus => "=".into(),
                    Key::Minus => "-".into(),
                    Key::Comma => ",".into(),
                    k if k.name().len() == 1 => k.name().to_lowercase(),
                    _ => return None,
                })
            };
            i.events.retain(|e| {
                let egui::Event::Key {
                    key,
                    modifiers: m,
                    pressed: true,
                    ..
                } = e
                else {
                    return true;
                };
                if *key == Key::Tab && m.ctrl {
                    step = if m.shift { -1 } else { 1 };
                    return false;
                }
                // Control and Alt together type characters on many keyboards.
                if m.command && m.alt || (crate::widgets::MAC && m.ctrl) {
                    return true;
                }
                let shift = m.shift && *key != Key::Plus;
                let Some(id) =
                    named(*key).and_then(|k| commands::find(m.command, m.alt, shift, &k))
                else {
                    return true;
                };
                hits.push(id);
                false
            });
            if self.finder.open && self.dialog.is_none() {
                let was = i.events.len();
                if i.consume_key(Modifiers::NONE, Key::F3) {
                    hits.push(CommandId::Find);
                    step = 100;
                } else if i.consume_key(Modifiers::SHIFT, Key::F3) {
                    step = -100;
                }
                debug_assert!(i.events.len() <= was);
            }
        });
        match step {
            100 => {
                hits.pop();
                self.find_step(false);
            }
            -100 => self.find_step(true),
            0 => {}
            s if !self.docs.is_empty() && !modal => {
                let n = self.docs.len() as i32;
                self.activate((self.active as i32 + s).rem_euclid(n) as usize);
            }
            _ => {}
        }
        for id in hits {
            if !modal {
                self.run(id);
            }
        }
    }

    // ---- Work around each frame ----

    fn receive(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Opened(list) => self.opened(list),
                Msg::Saved { doc, state, result } => self.saved(doc, state, result),
                Msg::Listed(dir, r) => self.side.set_listing(dir, r),
                Msg::Changed(paths) => self.changed(&paths),
                Msg::OnDisk(id, r) => self.on_disk(id, r),
                Msg::Highlight(o) => match o {
                    highlight::Output::Lines {
                        doc,
                        revision,
                        first,
                        lines,
                    } => {
                        if let Some(d) = self.doc_mut(doc) {
                            d.view.set_spans(&d.buf, revision, first, lines);
                        }
                    }
                    highlight::Output::Folds {
                        doc,
                        revision,
                        folds,
                    } => {
                        if let Some(d) = self.doc_mut(doc) {
                            d.view.set_folds(&d.buf, revision, folds);
                        }
                    }
                },
                Msg::Rendered {
                    doc,
                    revision,
                    took,
                    stats,
                    result,
                } => {
                    self.render_took = took;
                    if let Some(d) = self.doc_mut(doc) {
                        tracing::debug!(revision, ?took, "rendered");
                        d.stats = Some(stats);
                        if let Some(r) = &result {
                            d.preview.set(Arc::clone(r));
                        }
                        d.rendered = result;
                    }
                    self.images.refresh(&self.ctx.clone());
                }
                Msg::Searched(seq, r) => self.side.search.done(seq, r),
                Msg::Found(doc, seq, m) => {
                    if self.finder.seq == seq && self.current().is_some_and(|d| d.id == doc) {
                        self.finder.matches = m;
                        self.mark_current();
                    }
                }
                Msg::Picked(p, paths) => self.picked(p, paths),
                Msg::FileOp(Ok(op)) => self.file_op_done(op),
                Msg::FileOp(Err(e)) => self.fail(&e),
                Msg::Exported(Ok(p)) => self.status = format!("Exported {}", short(&p)),
                Msg::Exported(Err(e)) => self.fail(&e),
                Msg::Arrived(paths) => {
                    self.open_any(paths);
                    self.ctx
                        .send_viewport_cmd(ViewportCommand::Minimized(false));
                    self.ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Msg::Font(name, data) => match data {
                    Some((bytes, index)) => {
                        self.ctx
                            .set_fonts(style::fonts(Some((&name, bytes, index))));
                        self.font_loaded = name;
                    }
                    None => self.status = format!("{name} is not installed, using Cascadia Code"),
                },
                Msg::FontList(names) => self.fonts.extend(names),
                Msg::AllFiles(list) => self.all_files = Arc::new(list),
                #[cfg(target_os = "macos")]
                Msg::Quit => self.ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }

    pub(crate) fn picked(&mut self, p: Pick, paths: Vec<PathBuf>) {
        match p {
            Pick::Open => self.open_any(paths),
            Pick::Folder => {
                if let Some(p) = paths.into_iter().next() {
                    self.open_folder(p);
                    self.side.show(Panel::Explorer);
                }
            }
            Pick::SaveAs(id) => {
                let Some(path) = paths.into_iter().next() else {
                    // Backing out of the save also backs out of what was to follow it.
                    self.quit_after_saves = false;
                    if let Some(d) = self.doc_mut(id) {
                        d.close_after_save = false;
                    }
                    return;
                };
                let other = |d: &&Doc| d.id != id && d.path.as_ref() == Some(&path);
                if let Some(o) = self.docs.iter().find(other) {
                    let msg = format!("{} is open in another tab. Close it first.", o.title);
                    self.quit_after_saves = false;
                    if let Some(d) = self.doc_mut(id) {
                        d.close_after_save = false;
                    }
                    self.fail(&NspError::new(ErrorCode::InvalidInput, msg));
                    return;
                }
                self.write(id, Some(path), Expect::Anything);
            }
            Pick::Export(id, format) => {
                let (Some(path), Some(d)) = (paths.into_iter().next(), self.doc_mut(id)) else {
                    return;
                };
                let (rope, title, eol) = (d.buf.rope().clone(), d.title.clone(), d.eol);
                let bus = self.bus.clone();
                self.status = "Exporting…".into();
                self.io.push(move || {
                    let text = rope.to_string();
                    let out = match format {
                        Format::Html => export::html(&text, &title),
                        Format::Markdown | Format::Text => text,
                    };
                    let out = eol.from_buffer(&out);
                    let r = files::write_atomic(&path, out.as_bytes());
                    bus.send(Msg::Exported(r.map(|()| path)));
                });
            }
        }
    }

    pub fn pick(&mut self, p: Pick) {
        self.picks.push(p);
    }

    /// Opens the system's own file dialogs.
    fn show_pickers(&mut self, frame: &eframe::Frame) {
        for p in std::mem::take(&mut self.picks) {
            let mut d = rfd::AsyncFileDialog::new().set_parent(frame);
            let doc = match &p {
                Pick::SaveAs(id) | Pick::Export(id, _) => self.doc_mut(*id),
                _ => self.docs.get_mut(self.active),
            };
            let folder = doc.as_ref().and_then(|d| d.folder().map(Path::to_owned));
            if let Some(f) = folder.or_else(|| self.side.root().map(Path::to_owned)) {
                d = d.set_directory(f);
            }
            let title = p.clone();
            let title = match title {
                Pick::SaveAs(id) | Pick::Export(id, _) => {
                    self.index(id).map(|i| self.docs[i].title.clone())
                }
                _ => None,
            };
            let title = title.unwrap_or_default();
            type Files = std::pin::Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>>;
            let one =
                |h: Option<rfd::FileHandle>| h.map(|h| h.path().to_owned()).into_iter().collect();
            let wait: Files = match &p {
                Pick::Open => {
                    let f = d
                        .set_title("Open files")
                        .add_filter("All files", &["*"])
                        .add_filter("Markdown", &["md", "markdown", "mdown", "mkd", "mdx"])
                        .add_filter("Text", &["txt", "log", "rst"])
                        .pick_files();
                    Box::pin(async move {
                        let v = f.await.unwrap_or_default();
                        v.iter().map(|h| h.path().to_owned()).collect()
                    })
                }
                Pick::Folder => {
                    let f = d.set_title("Open a folder").pick_folder();
                    Box::pin(async move { one(f.await) })
                }
                Pick::SaveAs(_) => {
                    let f = d.set_title("Save as").set_file_name(&title).save_file();
                    Box::pin(async move { one(f.await) })
                }
                Pick::Export(_, format) => {
                    let ext = format.extension();
                    let stem = title.rsplit_once('.').map_or(title.as_str(), |t| t.0);
                    let stem = if stem.is_empty() { "document" } else { stem };
                    let f = d
                        .set_title("Export")
                        .set_file_name(format!("{stem}.{ext}"))
                        .add_filter(ext.to_uppercase(), &[ext])
                        .save_file();
                    Box::pin(async move { one(f.await) })
                }
            };
            self.bus
                .spawn(move || Msg::Picked(p, pollster::block_on(wait)));
        }
    }

    /// Whether the blurred desktop shows through the window right now.
    pub fn shows_desktop(&self) -> bool {
        self.sees_desktop && self.theme.liquid && !self.less_transparency()
    }

    fn less_transparency(&self) -> bool {
        self.config.reduce_transparency || self.wishes.less_transparency
    }

    pub fn logo_of(&mut self, night: bool) -> Option<egui::TextureHandle> {
        let ctx = &self.ctx;
        let slot = &mut self.logos[usize::from(night)];
        if slot.is_none() {
            let name = if night { "logo-dark" } else { "logo" };
            *slot = picture(ctx, name, desktop::logo(night));
        }
        slot.clone()
    }

    fn keep_theme(&mut self, frame: &eframe::Frame) {
        // People change these in the settings of the system and then come back.
        if self
            .ctx
            .input(|i| i.raw.events.contains(&egui::Event::WindowFocused(true)))
        {
            self.wishes = desktop::wishes();
        }
        let dark = self.ctx.system_theme() != Some(egui::Theme::Light);
        let t = theme::resolve(&self.config.theme, dark);
        let calm = self.config.reduce_motion || self.wishes.less_motion;
        if self.styled != Some((t.id, calm)) {
            self.styled = Some((t.id, calm));
            self.theme = t;
            style::apply(&self.ctx, t, calm);
            paint::turn_lamp(&self.ctx);
        }
        let night = self.config.dark_icon(t.dark);
        if self.worn != Some(night) {
            self.worn = Some(night);
            self.logo = self.logo_of(night);
            self.mark = picture(&self.ctx, "mark", desktop::mark(night));
            desktop::wear(frame, night);
        }
        let full = self.ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if self.rounded != Some(full) {
            self.rounded = Some(full);
            desktop::round(frame, full);
        }
        let want = (self.shows_desktop(), t.dark);
        if self.sees_desktop && self.blurred != Some(want) {
            // Nothing has to be taken back before it was asked for once.
            if want.0 || self.blurred.is_some() {
                desktop::blur(frame, want.0, want.1);
            }
            self.blurred = Some(want);
        }
        let mut stage = paint::stage(&self.ctx);
        let (engine, solid) = (&self.engine, self.less_transparency());
        let on = engine.is_some() && !solid;
        if stage.engine.is_some() != on
            || stage.desktop != want.0
            || stage.solid != solid
            || stage.night != night
        {
            stage.engine = engine.clone().filter(|_| on);
            stage.desktop = want.0;
            stage.solid = solid;
            stage.night = night;
            paint::set_stage(&self.ctx, stage);
        }
    }

    pub fn load_font(&mut self) {
        let name = self.config.font_family.clone();
        if name == style::CASCADIA || name == style::JETBRAINS || name == self.font_loaded {
            return;
        }
        self.bus.spawn(move || {
            let data = style::find_font(&name);
            Msg::Font(name, data)
        });
    }

    fn mono(&self) -> egui::FontFamily {
        let name = &self.config.font_family;
        let ready = [style::CASCADIA, style::JETBRAINS, &self.font_loaded];
        if ready.contains(&name.as_str()) {
            egui::FontFamily::Name(name.as_str().into())
        } else {
            egui::FontFamily::Monospace
        }
    }

    fn render_if_needed(&mut self) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let revision = d.buf.revision();
        if d.sent == Some(revision) {
            self.render_due = None;
            return;
        }
        let now = Instant::now();
        // Rendering a huge document takes a while; don't do it on every pause.
        let wait = if d.sent.is_none() {
            Duration::ZERO
        } else {
            RENDER_DELAY.max(self.render_took)
        };
        let due = *self.render_due.get_or_insert(now + wait);
        if now < due {
            self.ctx.request_repaint_after(due - now);
            return;
        }
        self.render_due = None;
        d.sent = Some(revision);
        if let Some(r) = &self.renderer {
            let replaced = r.submit(RenderJob {
                doc: d.id,
                revision,
                rope: d.buf.rope().clone(),
                markdown: d.is_markdown(),
            });
            let id = d.id;
            if let Some(other) = replaced.filter(|j| j.doc != id)
                && let Some(d) = self.doc_mut(other.doc)
            {
                d.sent = None;
            }
        }
    }

    fn session(&self) -> Session {
        let mut tabs = Vec::new();
        let mut active = None;
        for (i, d) in self.docs.iter().enumerate() {
            let Some(path) = d.path.clone() else { continue };
            if i == self.active {
                active = Some(tabs.len());
            }
            let (line, column) = d.buf.line_col(d.buf.primary().head);
            tabs.push(SessionTab {
                path,
                line: line + 1,
                column: column + 1,
            });
        }
        Session {
            tabs,
            active,
            view_mode: self.mode,
            workspace: self.side.root().map(Path::to_owned),
        }
    }

    fn persist(&mut self) {
        let now = Instant::now();
        if self.config != self.config_saved {
            let due = *self.config_due.get_or_insert(now + CONFIG_DELAY);
            if now >= due {
                self.config_due = None;
                self.config_saved = self.config.clone();
                let (c, dir, bus) = (self.config.clone(), self.data_dir.clone(), self.bus.clone());
                self.io.push(move || {
                    if let Err(e) = c.save(&dir) {
                        bus.send(Msg::FileOp(Err(e)));
                    }
                });
            } else {
                self.ctx.request_repaint_after(due - now);
            }
        }
        if !self.settled {
            return;
        }
        // Nothing below asks for another frame unless there is something left to write, so
        // an idle window uses no processor time.
        let session = self.session();
        if session != self.session_saved {
            if now >= self.session_due {
                self.session_due = now + SESSION_DELAY;
                self.session_saved = session.clone();
                let dir = self.data_dir.clone();
                self.io.push(move || {
                    if let Err(e) = session.save(&dir) {
                        tracing::warn!("couldn't save the session: {e}");
                    }
                });
            } else {
                self.ctx.request_repaint_after(self.session_due - now);
            }
        }
        let recovery = self.config.crash_recovery;
        let stale = |d: &Doc| {
            if d.is_dirty() && recovery {
                d.drafted != Some(d.buf.state())
            } else {
                d.drafted.is_some()
            }
        };
        // Text that was just discarded must not be written again in the last frame.
        if self.leaving || !self.docs.iter().any(stale) {
            return;
        }
        if now < self.drafts_due {
            self.ctx.request_repaint_after(self.drafts_due - now);
        } else {
            self.drafts_due = now + DRAFT_DELAY;
            for d in &mut self.docs {
                let state = d.buf.state();
                if d.is_dirty() && recovery {
                    if d.drafted == Some(state) {
                        continue;
                    }
                    d.drafted = Some(state);
                    let (store, key, rope) = (
                        Arc::clone(&self.drafts),
                        d.draft_key.clone(),
                        d.buf.rope().clone(),
                    );
                    let (path, title, stamp) = (d.path.clone(), d.title.clone(), d.stamp);
                    self.io.push(move || {
                        let text = rope.to_string();
                        let draft = Draft {
                            path,
                            title,
                            text,
                            stamp,
                        };
                        if let Err(e) = store.write(&key, &draft) {
                            tracing::warn!("couldn't write a recovery copy: {e}");
                        }
                    });
                } else if d.drafted.take().is_some() {
                    let (store, key) = (Arc::clone(&self.drafts), d.draft_key.clone());
                    self.io.push(move || store.remove(&key));
                }
            }
        }
    }

    fn keep_watching(&mut self) {
        let Some(w) = &mut self.watcher else { return };
        let mut dirs: BTreeSet<_> = self.side.dirs().into_iter().collect();
        dirs.extend(
            self.docs
                .iter()
                .filter_map(|d| d.folder().map(Path::to_owned)),
        );
        w.watch_only(&dirs);
    }

    fn keep_title(&mut self) {
        let title = match self.current() {
            Some(d) => format!(
                "{}{} — {NAME}",
                if d.is_dirty() { "• " } else { "" },
                d.title
            ),
            None => NAME.to_owned(),
        };
        if title != self.title {
            self.ctx
                .send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    // ---- The editing area ----

    pub fn editor_pane(&mut self, ui: &mut Ui, rect: Rect, pad: [f32; 2]) -> bool {
        self.refresh_matches();
        let look = Look {
            font: self.mono(),
            size: self.config.font_size as f32,
            wrap: self.config.word_wrap,
            theme: self.theme,
            markdown: self.current().is_some_and(Doc::is_markdown),
            editable: self.current().is_some_and(|d| !d.lossy),
            pad,
        };
        let Some(d) = self.docs.get_mut(self.active) else {
            return false;
        };
        let id = egui::Id::unique(("editor", d.id));
        let wants_focus = self.focus_editor && self.dialog.is_none();
        if wants_focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let marks = Marks {
            found: &self.finder.matches,
            current: self.finder.current,
        };
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        let out = d.view.show(&mut ui, id, &mut d.buf, &look, marks);
        if wants_focus {
            // A dialog that has just closed still holds the focus back for a frame.
            self.focus_editor = !ui.memory(|m| m.has_focus(id));
            if self.focus_editor {
                ui.ctx().request_repaint();
            }
        }
        if out.refused {
            self.status = "This file isn't plain text, so it can't be edited".into();
        }
        if self.coloured != d.id {
            self.coloured = d.id;
            d.view.ask_again();
        }
        if let Some((dirty_from, visible)) = d.view.highlight_request(&d.buf)
            && let Some(h) = &self.highlighter
        {
            h.submit(highlight::Request {
                doc: d.id,
                revision: d.buf.revision(),
                rope: d.buf.rope().clone(),
                filename: d.title.clone(),
                dirty_from,
                visible,
            });
        }
        out.scrolled
    }

    pub fn preview_pane(&mut self, ui: &mut Ui, rect: Rect, pad: [f32; 2]) -> bool {
        let Some(d) = self.docs.get_mut(self.active) else {
            return false;
        };
        let folder = d.path.as_deref().and_then(Path::parent).map(Path::to_owned);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        let id = egui::Id::unique(("preview", d.id));
        let out = d.preview.show(
            &mut ui,
            id,
            self.theme,
            &mut self.images,
            folder.as_deref(),
            pad,
        );
        if let Some(link) = out.link {
            self.follow(&link, folder.as_deref());
        }
        out.scrolled
    }

    pub fn sync(&mut self, editor: bool, preview: bool) {
        if let Some(d) = self.docs.get_mut(self.active) {
            if editor {
                d.preview.scroll_to_line(d.view.top_line());
            } else if preview {
                d.view.scroll_to_line(d.preview.top_line());
            }
        }
    }

    fn follow(&mut self, link: &str, folder: Option<&Path>) {
        let lower = link.to_ascii_lowercase();
        if ["https://", "http://", "mailto:"]
            .iter()
            .any(|s| lower.starts_with(s))
        {
            if let Err(e) = webbrowser::open(link) {
                let msg = format!("The link couldn't be opened: {e}");
                self.fail(&NspError::new(ErrorCode::Io, msg));
            }
            return;
        }
        match folder.and_then(|f| crate::images::local_path(link, f)) {
            Some(p) => self.open_any(vec![p]),
            None => self.status = format!("{link} can't be opened from here"),
        }
    }

    pub fn language(&self) -> &'static str {
        self.current().map_or("", |d| language::label(&d.title))
    }
}

impl eframe::App for NspApp {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if let Some((start, _)) = &self.bench {
            self.phases += &format!(" frame {}", start.elapsed().as_millis());
        }
        self.receive();
        self.keep_theme(frame);
        self.keys();
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        let paths: Vec<_> = dropped.iter().map(|f| f.path().to_owned()).collect();
        if !paths.is_empty() {
            self.open_any(paths);
        }
        self.watch_for_quit();
        self.render_if_needed();
        self.persist();
        self.keep_watching();
        self.keep_title();
        self.show_pickers(frame);
        if let Some(t) = &self.toast {
            let left = t.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.toast = None;
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.draw(ui, frame);
        self.note_startup();
        self.fit_small_screen();
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.shows_desktop() {
            return [0.0; 4];
        }
        style::color(self.theme.bg_app).to_normalized_gamma_f32()
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let (Some(glass), Some(gl)) = (&self.engine, gl) {
            glass.destroy(gl);
        }
        self.finish();
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn on_exit(&mut self) {
        self.finish();
    }
}

impl NspApp {
    /// With files to open, the app is ready when their text is on the screen. The frame
    /// after that one is the first moment at which this is certain.
    fn note_startup(&mut self) {
        let Some((start, _)) = &self.bench else {
            return;
        };
        self.phases += &format!(" drawn {}", start.elapsed().as_millis());
        if !self.settled {
            return;
        }
        if self.ctx.cumulative_frame_nr() < 2 {
            self.ctx.request_repaint();
        } else if let Some((start, out)) = self.bench.take()
            && let Err(e) = std::fs::write(
                &out,
                format!("{:.1}{}", start.elapsed().as_secs_f64() * 1e3, self.phases),
            )
        {
            tracing::warn!("couldn't write the startup time: {e}");
        }
    }

    /// A window that has no room at its usual size fills the screen instead.
    fn fit_small_screen(&mut self) {
        let Some(screen) = self.ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        if std::mem::take(&mut self.first_start) {
            let window = self.ctx.content_rect().size();
            // The taskbar or a panel needs some of the height.
            if window.x > screen.x * 0.95 || window.y > screen.y * 0.92 {
                let fill = egui::ViewportCommand::Maximized(true);
                self.ctx.send_viewport_cmd(fill);
            }
        }
    }

    /// Writes everything that is still waiting. The last thing the app does.
    pub fn finish(&mut self) {
        let clean = |d: &&Doc| !d.is_dirty();
        let saved: Vec<_> = self.docs.iter().filter(clean).map(|d| d.id).collect();
        for id in saved {
            self.drop_draft(id);
        }
        // Older settings may still be on their way, so the newest go last.
        self.io.finish();
        if let Err(e) = self.config.save(&self.data_dir) {
            tracing::warn!("couldn't save the settings: {e}");
        }
        if self.settled
            && let Err(e) = self.session().save(&self.data_dir)
        {
            tracing::warn!("couldn't save the session: {e}");
        }
    }
}
