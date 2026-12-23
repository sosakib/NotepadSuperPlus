//! The whole window, driven by keys and clicks as a person would.

use crate::app::{NspApp, Options};
use crate::dialogs::Dialog;
use crate::sidebar::Panel;
use eframe::egui::accesskit::Role;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, ViewportEvent, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use nsp_core::session::ViewMode;
use nsp_core::theme;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    command: true,
    ..Modifiers::NONE
};

struct App {
    h: Harness<'static, NspApp>,
    dir: PathBuf,
}

/// A folder with a data folder in it.
fn home() -> (TempDir, PathBuf) {
    let t = TempDir::new().unwrap();
    // The app compares canonical paths, and temporary folders are often behind a link.
    let dir = nsp_core::files::canonical(t.path()).unwrap();
    (t, dir)
}

impl App {
    fn start(dir: &Path, paths: Vec<PathBuf>, first: bool) -> Self {
        let data_dir = dir.join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let listener = first.then(|| crate::instance::listen(&data_dir).unwrap());
        let opts = Options {
            data_dir,
            paths,
            listener,
            first_start: false,
            bench: None,
        };
        let h = Harness::builder()
            .with_size(vec2(1180.0, 760.0))
            .with_step_dt(1.0 / 60.0)
            .build_eframe(move |cc| NspApp::new(&cc.egui_ctx, opts));
        let mut app = Self {
            h,
            dir: dir.to_owned(),
        };
        app.steps(3);
        app
    }

    /// Opens one file and puts the keyboard in its text.
    fn with_file(dir: &Path, name: &str, text: &str) -> Self {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        let mut app = Self::start(dir, vec![path], false);
        app.until("the file opens", |a| a.docs.len() == 1);
        app.steps(3);
        app
    }

    fn steps(&mut self, n: usize) {
        self.h.run_steps(n);
    }

    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&NspApp) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(self.h.state()) {
            assert!(Instant::now() < end, "waited too long until {what}");
            self.h.step();
            std::thread::sleep(Duration::from_millis(4));
        }
        self.steps(2);
    }

    fn key(&mut self, m: Modifiers, k: Key) {
        self.h.key_press_modifiers(m, k);
        self.steps(2);
    }

    fn cmd(&mut self, k: Key) {
        self.key(Modifiers::COMMAND, k);
    }

    fn write(&mut self, text: &str) {
        self.h.event(Event::Text(text.into()));
        self.steps(2);
    }

    #[track_caller]
    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.steps(3);
    }

    /// For a label that is on the screen more than once.
    #[track_caller]
    fn click_role(&mut self, role: Role, label: &str) {
        self.h.get_by_role_and_label(role, label).click();
        self.steps(3);
    }

    fn text(&self) -> String {
        let a = self.h.state();
        a.docs[a.active].buf.rope().to_string()
    }

    fn on_disk(&self, name: &str) -> String {
        fs::read_to_string(self.dir.join(name)).unwrap()
    }

    fn quit(mut self) {
        self.h.state_mut().finish();
    }

    fn ask_to_close(&mut self) {
        let id = egui::ViewportId::ROOT;
        let input = self.h.input_mut();
        let v = input.viewports.entry(id).or_default();
        v.events.push(ViewportEvent::Close);
        self.h.step();
        let v = self.h.input_mut().viewports.entry(id).or_default();
        v.events.clear();
        self.steps(2);
    }
}

#[test]
fn typing_and_saving_keeps_the_line_endings() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "one\r\ntwo\r\n");
    a.write("# ");
    assert_eq!(a.text(), "# one\ntwo\n");
    assert!(a.h.state().docs[0].is_dirty());
    a.cmd(Key::S);
    a.until("it is saved", |a| !a.docs[0].is_dirty());
    assert_eq!(a.on_disk("note.md"), "# one\r\ntwo\r\n");
    a.cmd(Key::Z);
    assert_eq!(a.text(), "one\ntwo\n");
    assert!(a.h.state().docs[0].is_dirty());
}

#[test]
fn a_change_on_disk_is_picked_up_or_asked_about() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "one\n");
    a.steps(5);
    std::thread::sleep(Duration::from_millis(50));
    fs::write(dir.join("note.md"), "from outside\n").unwrap();
    a.until("the new text shows", |a| {
        a.docs[0].buf.rope() == "from outside\n"
    });
    assert!(!a.h.state().docs[0].is_dirty());

    a.write("mine ");
    fs::write(dir.join("note.md"), "outside again\n").unwrap();
    a.until("the conflict shows", |a| a.docs[0].conflict);
    a.cmd(Key::S);
    a.steps(5);
    assert_eq!(a.on_disk("note.md"), "outside again\n", "nothing is lost");
    a.click("Keep my changes");
    a.until("mine is saved", |a| !a.docs[0].is_dirty());
    assert_eq!(a.on_disk("note.md"), "mine from outside\n");
}

#[test]
fn finding_and_replacing() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.txt", "cat dog cat bird cat\n");
    a.cmd(Key::F);
    a.write("cat");
    a.until("matches", |a| a.finder.matches.len() == 3);
    a.key(Modifiers::NONE, Key::Enter);
    a.key(Modifiers::NONE, Key::Escape);
    assert!(!a.h.state().finder.open);
    a.cmd(Key::H);
    a.steps(2);
    a.h.state_mut().finder.with = "cow".into();
    a.steps(2);
    a.click("All");
    assert_eq!(a.text(), "cow dog cow bird cow\n");
}

#[test]
fn the_palette_runs_commands() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "# Hi\n");
    a.key(SHIFT_CMD, Key::P);
    assert!(matches!(a.h.state().dialog, Some(Dialog::Palette(_))));
    a.write("view split");
    a.key(Modifiers::NONE, Key::Enter);
    assert!(a.h.state().dialog.is_none());
    assert_eq!(a.h.state().mode, ViewMode::Split);
    a.until("the preview is ready", |a| a.docs[0].rendered.is_some());
    // The keyboard is back in the text.
    a.write("x");
    assert_eq!(a.text(), "x# Hi\n");
    // Unless the command wants it somewhere else.
    a.key(SHIFT_CMD, Key::P);
    a.write("find in file");
    a.key(Modifiers::NONE, Key::Enter);
    a.steps(2);
    a.write("hi");
    assert_eq!(a.h.state().finder.query, "hi");
    assert_eq!(a.text(), "x# Hi\n");
    fs::create_dir(dir.join("work")).unwrap();
    a.h.state_mut().open_folder(dir.join("work"));
    a.key(SHIFT_CMD, Key::P);
    a.write("search in workspace");
    a.key(Modifiers::NONE, Key::Enter);
    a.steps(2);
    a.write("zebra");
    assert_eq!(a.h.state().side.search.query, "zebra");
}

#[test]
fn tabs_open_switch_and_ask_before_closing() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "saved\n");
    a.cmd(Key::N);
    a.write("draft");
    assert_eq!(a.h.state().docs.len(), 2);
    let ctrl_tab = |a: &mut App| {
        a.key(
            Modifiers {
                ctrl: true,
                command: !crate::widgets::MAC,
                ..Modifiers::NONE
            },
            Key::Tab,
        );
    };
    ctrl_tab(&mut a);
    assert_eq!(a.h.state().active, 0);
    ctrl_tab(&mut a);
    a.cmd(Key::W);
    assert!(matches!(a.h.state().dialog, Some(Dialog::Close(_))));
    a.click("Cancel");
    assert_eq!(a.h.state().docs.len(), 2);
    a.cmd(Key::W);
    a.click("Don't save");
    assert_eq!(a.h.state().docs.len(), 1);
    a.cmd(Key::W);
    assert!(a.h.state().docs.is_empty(), "nothing to ask about");
}

#[test]
fn closing_with_save_writes_first() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "text\n");
    a.write("more ");
    a.cmd(Key::W);
    a.click_role(Role::Button, "Save");
    a.until("the tab closes", |a| a.docs.is_empty());
    assert_eq!(a.on_disk("note.md"), "more text\n");
}

#[test]
fn quitting_asks_only_when_something_is_unsaved() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "text\n");
    a.ask_to_close();
    assert!(a.h.state().dialog.is_none());
    a.write("more ");
    a.ask_to_close();
    assert!(matches!(a.h.state().dialog, Some(Dialog::Quit)));
    a.click("Save all");
    a.until("it is saved", |a| !a.docs[0].is_dirty());
    assert_eq!(a.on_disk("note.md"), "more text\n");
}

#[test]
fn the_session_comes_back() {
    let (_t, dir) = home();
    fs::create_dir(dir.join("work")).unwrap();
    for n in ["a.md", "b.rs", "c.txt"] {
        fs::write(dir.join("work").join(n), "one\ntwo\nthree\n").unwrap();
    }
    let w = dir.join("work");
    let mut a = App::start(&dir, vec![w.clone()], false);
    a.until("the folder is listed", |a| a.side.listed(&w));
    for (n, count) in [("a.md", 1), ("b.rs", 2), ("c.txt", 3)] {
        a.click_role(Role::TreeItem, n);
        a.until("it opens", |a| a.docs.len() == count);
    }
    a.h.state_mut().activate(0);
    a.cmd(Key::Num3);
    a.h.state_mut().activate(1);
    a.steps(2);
    a.key(Modifiers::NONE, Key::ArrowDown);
    a.quit();

    let mut b = App::start(&dir, vec![], false);
    b.until("the tabs are back", |a| a.docs.len() == 3);
    let s = b.h.state();
    let titles: Vec<_> = s.docs.iter().map(|d| d.title.as_str()).collect();
    assert_eq!(titles, ["a.md", "b.rs", "c.txt"]);
    assert_eq!((s.active, s.mode), (1, ViewMode::Split));
    assert_eq!(s.side.root(), Some(w.as_path()));
    let d = &s.docs[1];
    assert_eq!(d.buf.line_col(d.buf.primary().head), (1, 0));
}

#[test]
fn unsaved_text_survives_a_crash() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "saved\n");
    a.write("not yet ");
    a.cmd(Key::N);
    a.write("never saved");
    a.until("recovery copies exist", |a| {
        let states = a.docs.iter().map(|d| d.drafted == Some(d.buf.state()));
        states.into_iter().all(|s| s)
    });
    // The writer has to finish, but nothing else does: this is not a clean exit.
    let store = nsp_core::drafts::DraftStore::new(&dir.join("data"));
    let end = Instant::now() + Duration::from_secs(10);
    while store.load_all().len() < 2 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
    std::mem::forget(a);

    let mut b = App::start(&dir, vec![], true);
    b.until("both are back", |a| a.docs.len() == 2);
    let mut texts: Vec<_> =
        b.h.state()
            .docs
            .iter()
            .map(|d| d.buf.rope().to_string())
            .collect();
    texts.sort();
    assert_eq!(texts, ["never saved", "not yet saved\n"]);
    assert!(b.h.state().docs.iter().all(|d| d.is_dirty()));
    assert_eq!(b.on_disk("note.md"), "saved\n");
}

#[test]
fn searching_the_folder_opens_the_line() {
    let (_t, dir) = home();
    fs::create_dir(dir.join("work")).unwrap();
    fs::write(dir.join("work/a.txt"), "nothing\n\nthe needle here\n").unwrap();
    let mut a = App::start(&dir, vec![dir.join("work")], false);
    a.key(SHIFT_CMD, Key::F);
    assert_eq!(a.h.state().side.panel, Panel::Search);
    a.write("needle");
    let end = Instant::now() + Duration::from_secs(20);
    while a.h.query_by_label_contains("the needle here").is_none() {
        assert!(Instant::now() < end, "no result");
        a.h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    a.h.get_by_label_contains("the needle here").click();
    a.until("it opens", |a| a.docs.len() == 1);
    let d = &a.h.state().docs[0];
    assert_eq!(d.buf.line_col(d.buf.primary().head).0, 2);
}

#[test]
fn files_are_made_and_renamed_in_the_explorer() {
    let (_t, dir) = home();
    let work = dir.join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("old.md"), "text\n").unwrap();
    let mut a = App::start(&dir, vec![work.clone()], false);
    a.until("listed", |a| a.side.listed(&work));
    a.h.get_by_role_and_label(Role::TreeItem, "old.md")
        .click_secondary();
    a.steps(3);
    a.click("Rename…");
    a.cmd(Key::A);
    a.write("new.md");
    a.key(Modifiers::NONE, Key::Enter);
    let end = Instant::now() + Duration::from_secs(10);
    while !work.join("new.md").exists() {
        assert!(Instant::now() < end, "not renamed");
        a.h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!work.join("old.md").exists());
}

#[test]
fn settings_change_and_are_kept() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.md", "text\n");
    a.cmd(Key::Comma);
    a.click_role(Role::RadioButton, "Aurora");
    assert_eq!(a.h.state().theme.name, "Aurora");
    a.click_role(Role::Tab, "Editor");
    let wrap = a.h.state().config.word_wrap;
    a.click_role(Role::Switch, "Soft word wrap");
    assert_eq!(a.h.state().config.word_wrap, !wrap);
    a.key(Modifiers::NONE, Key::Escape);
    assert!(a.h.state().dialog.is_none());
    a.quit();
    let b = App::start(&dir, vec![], false);
    assert_eq!(b.h.state().theme.name, "Aurora");
    assert_eq!(b.h.state().config.word_wrap, !wrap);
}

#[test]
fn copying_and_cutting_reach_the_clipboard() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.txt", "alpha\nbeta\n");
    a.cmd(Key::A);
    let copied = |a: &App| {
        let out = &a.h.output().platform_output.commands;
        out.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
    };
    a.h.event(Event::Copy);
    a.h.step();
    assert_eq!(copied(&a).unwrap().replace("\r\n", "\n"), "alpha\nbeta\n");
    a.h.event(Event::Cut);
    a.h.step();
    assert!(copied(&a).is_some());
    assert_eq!(a.text(), "");
    a.h.event(Event::Paste("x\r\ny".into()));
    a.steps(2);
    assert_eq!(a.text(), "x\ny");
}

#[test]
fn the_mouse_places_the_caret_and_selects() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "note.txt", "first line\nsecond line\n");
    let pos = |a: &App, dx: f32, row: f32| -> Pos2 {
        let r = a.h.get_by_role(Role::MultilineTextInput).rect();
        r.left_top() + vec2(dx, 11.0 + row * 22.0)
    };
    for _ in 0..2 {
        for pressed in [true, false] {
            let at = pos(&a, 90.0, 1.0);
            a.h.hover_at(at);
            a.h.event(Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            a.h.step();
        }
    }
    a.steps(2);
    a.write("2nd");
    assert_eq!(a.text(), "first line\n2nd line\n");
}

#[test]
fn the_preview_follows_the_caret() {
    let (_t, dir) = home();
    let mut a = App::with_file(&dir, "long.md", &"Some words.\n\n".repeat(400));
    a.cmd(Key::Num3);
    a.until("the preview is ready", |a| {
        a.docs[a.active].rendered.is_some()
    });
    a.steps(5);
    assert!(a.h.state().docs[0].preview.top_line() < 1.0);
    a.cmd(Key::End);
    a.steps(5);
    let d = &a.h.state().docs[0];
    assert!(d.view.top_line() > 700.0);
    assert!(d.preview.top_line() > 700.0, "{}", d.preview.top_line());
}

#[test]
fn every_theme_and_size_draws() {
    let (_t, dir) = home();
    let text = "# Title\n\n- [x] one\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n> [!NOTE]\n> hi\n";
    let mut a = App::with_file(&dir, "note.md", text);
    a.cmd(Key::Num3);
    a.until("the preview is ready", |a| a.docs[0].rendered.is_some());
    for t in theme::THEMES {
        a.h.state_mut().config.theme = t.id.into();
        a.steps(2);
        assert_eq!(a.h.state().theme.id, t.id);
    }
    for (w, h) in [(640.0, 480.0), (820.0, 500.0), (2560.0, 1440.0)] {
        a.h.set_size(vec2(w, h));
        for m in [ViewMode::Source, ViewMode::Preview, ViewMode::Split] {
            a.h.state_mut().set_mode(m);
            a.steps(2);
        }
        a.cmd(Key::Comma);
        a.steps(2);
        a.key(Modifiers::NONE, Key::Escape);
        a.cmd(Key::H);
        a.key(Modifiers::NONE, Key::Escape);
    }
    a.cmd(Key::W);
    a.steps(3);
    assert!(a.h.state().docs.is_empty(), "and the start page draws too");
}

/// Not a test of correctness: `cargo test --release -- --ignored --nocapture` prints how
/// long things take with a file far bigger than anyone writes.
#[test]
#[ignore = "a measurement, only useful in a release build"]
fn how_quick_is_a_large_file() {
    let (_t, dir) = home();
    let line = "2026-01-01 12:00:00 INFO worker 7 finished a job in 12 ms, 3 are waiting\n";
    let text = line.repeat(100_000_000 / line.len());
    let start = Instant::now();
    let mut a = App::with_file(&dir, "big.log", &text);
    println!("write and open 100 MB:  {:?}", start.elapsed());
    a.h.state_mut().docs[0]
        .buf
        .select_one(nsp_core::buffer::Selection::caret(50_000_000));
    a.steps(30);
    let mut worst = Duration::ZERO;
    let start = Instant::now();
    for _ in 0..200 {
        let one = Instant::now();
        a.h.event(Event::Text("x".into()));
        a.h.step();
        worst = worst.max(one.elapsed());
    }
    println!(
        "a key in the middle:    {:?}, worst {worst:?}",
        start.elapsed() / 200
    );
    let start = Instant::now();
    a.cmd(Key::S);
    a.until("it is saved", |a| !a.docs[0].is_dirty());
    println!("save 100 MB:            {:?}", start.elapsed());

    let md =
        "# Title\n\nSome *text* with `code` and a [link](x.md).\n\n- one\n- two\n\n".repeat(20_000);
    let (_t, dir) = home();
    let start = Instant::now();
    let mut b = App::with_file(&dir, "big.md", &md);
    b.cmd(Key::Num3);
    b.until("the preview is ready", |a| {
        a.docs[a.active].rendered.is_some()
    });
    println!(
        "open and preview {} MB: {:?}",
        md.len() / 1_000_000,
        start.elapsed()
    );
    let start = Instant::now();
    for _ in 0..100 {
        b.h.event(Event::Text("x".into()));
        b.h.step();
    }
    println!("a key with the preview: {:?}", start.elapsed() / 100);
}
