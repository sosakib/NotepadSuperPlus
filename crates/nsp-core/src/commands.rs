//! Every action a user can invoke by name or shortcut. The palette, the shortcut list and
//! the key handler all read this one table, so they can't disagree.

/// A key chord. `cmd` is Ctrl on Windows and Linux and Command on macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    pub cmd: bool,
    pub alt: bool,
    pub shift: bool,
    /// Lowercase key name: a letter, a digit, or one of `= - , escape f1`.
    pub key: &'static str,
}

impl Chord {
    const fn cmd(key: &'static str) -> Self {
        Self {
            cmd: true,
            alt: false,
            shift: false,
            key,
        }
    }
    const fn cmd_shift(key: &'static str) -> Self {
        Self {
            shift: true,
            ..Self::cmd(key)
        }
    }

    /// The parts to draw as key caps, in the platform's own style.
    pub fn parts(self, mac: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut add = |on: bool, mac_name: &str, name: &str| {
            if on {
                out.push(if mac { mac_name } else { name }.to_owned());
            }
        };
        if mac {
            // Apple's order: Option, Shift, Command.
            add(self.alt, "⌥", "");
            add(self.shift, "⇧", "");
            add(self.cmd, "⌘", "");
        } else {
            add(self.cmd, "", "Ctrl");
            add(self.alt, "", "Alt");
            add(self.shift, "", "Shift");
        }
        out.push(self.key.to_uppercase());
        out
    }
}

macro_rules! commands {
    ($($id:ident, $name:literal, $title:literal, $category:literal, $chord:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CommandId { $($id),* }

        #[derive(Debug, Clone, Copy)]
        pub struct Command {
            pub id: CommandId,
            pub name: &'static str,
            pub title: &'static str,
            pub category: &'static str,
            pub chord: Option<Chord>,
        }

        pub const COMMANDS: &[Command] = &[$(Command {
            id: CommandId::$id, name: $name, title: $title, category: $category, chord: $chord,
        }),*];
    };
}

commands! {
    NewFile, "file.new", "New File", "File", Some(Chord::cmd("n"));
    OpenFile, "file.open", "Open File…", "File", Some(Chord::cmd("o"));
    OpenFolder, "file.openFolder", "Open Folder…", "File", Some(Chord::cmd_shift("o"));
    GoToFile, "file.goTo", "Go to File…", "File", Some(Chord::cmd("p"));
    Save, "file.save", "Save", "File", Some(Chord::cmd("s"));
    SaveAs, "file.saveAs", "Save As…", "File", Some(Chord::cmd_shift("s"));
    CloseFile, "file.close", "Close File", "File", Some(Chord::cmd("w"));
    Export, "file.export", "Export Document…", "File", None;
    Find, "editor.find", "Find in File", "Editor", Some(Chord::cmd("f"));
    Replace, "editor.replace", "Find and Replace", "Editor", Some(Chord::cmd("h"));
    GoToLine, "editor.goToLine", "Go to Line…", "Editor", Some(Chord::cmd("g"));
    ToggleWordWrap, "editor.toggleWordWrap", "Toggle Word Wrap", "Editor",
        Some(Chord { cmd: false, alt: true, shift: false, key: "z" });
    FoldAll, "editor.foldAll", "Fold All", "Editor", None;
    UnfoldAll, "editor.unfoldAll", "Unfold All", "Editor", None;
    TogglePalette, "palette.toggle", "Command Palette", "General", Some(Chord::cmd_shift("p"));
    ViewSource, "view.source", "View: Source", "View", Some(Chord::cmd("1"));
    ViewPreview, "view.preview", "View: Preview", "View", Some(Chord::cmd("2"));
    ViewSplit, "view.split", "View: Split", "View", Some(Chord::cmd("3"));
    ToggleSidebar, "view.toggleSidebar", "Toggle Sidebar", "View", Some(Chord::cmd("b"));
    CycleTheme, "view.cycleTheme", "Cycle Theme", "View", None;
    ShowExplorer, "panel.explorer", "Show Explorer", "Go", None;
    ShowOutline, "panel.outline", "Show Outline", "Go", None;
    ShowSearch, "panel.search", "Search in Workspace", "Go", Some(Chord::cmd_shift("f"));
    ZoomIn, "view.zoomIn", "Zoom In", "View", Some(Chord::cmd("="));
    ZoomOut, "view.zoomOut", "Zoom Out", "View", Some(Chord::cmd("-"));
    ZoomReset, "view.zoomReset", "Reset Zoom", "View", Some(Chord::cmd("0"));
    Settings, "preferences.open", "Preferences: Open Settings", "Preferences", Some(Chord::cmd(","));
    About, "help.about", "About Notepad Super Plus", "Help", None;
}

impl CommandId {
    pub fn info(self) -> &'static Command {
        // The enum and the table are generated together, in the same order.
        &COMMANDS[self as usize]
    }
}

/// Matches a pressed chord to its command.
pub fn find(cmd: bool, alt: bool, shift: bool, key: &str) -> Option<CommandId> {
    COMMANDS
        .iter()
        .find(|c| {
            c.chord
                .is_some_and(|k| (k.cmd, k.alt, k.shift, k.key) == (cmd, alt, shift, key))
        })
        .map(|c| c.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn table_is_consistent() {
        let mut names = HashSet::new();
        let mut chords = HashSet::new();
        for (i, c) in COMMANDS.iter().enumerate() {
            assert_eq!(c.id as usize, i);
            assert!(names.insert(c.name), "duplicate {}", c.name);
            assert!(!c.title.is_empty() && !c.category.is_empty());
            if let Some(k) = c.chord {
                assert!(chords.insert(k), "conflict on {k:?}");
            }
        }
    }

    #[test]
    fn finds_by_exact_chord() {
        assert_eq!(find(true, false, true, "p"), Some(CommandId::TogglePalette));
        assert_eq!(find(true, false, false, "p"), Some(CommandId::GoToFile));
        assert_eq!(find(true, true, false, "p"), None);
        assert_eq!(
            find(false, true, false, "z"),
            Some(CommandId::ToggleWordWrap)
        );
    }

    #[test]
    fn shows_platform_key_names() {
        let k = CommandId::TogglePalette.info().chord.unwrap();
        assert_eq!(k.parts(false), ["Ctrl", "Shift", "P"]);
        assert_eq!(k.parts(true), ["⇧", "⌘", "P"]);
    }
}
