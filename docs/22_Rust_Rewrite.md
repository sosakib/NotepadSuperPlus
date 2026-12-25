# 22: Version 2, all in Rust

Version 1 was a web page in a window: React and CodeMirror on top of Tauri. Version 2 is one
native program. This document explains how it is put together and why. Where it disagrees with
the older design documents, it is right and they are history.

## The parts

```
crates/nsp-core    everything that isn't drawing. No window, no unsafe code, tested on its own
crates/nsp-glass   the glass, on the graphics card, for OpenGL and for Direct3D and Metal
crates/nsp-app     the window: editor, preview, explorer, dialogs, themes
vendor             one library with a small change, and why
tools/icons        draws the logo and one icon per file type
tools/package      builds the installers
packaging/         the templates for them, and a smoke test for each system
```

The interface is made with [egui](https://github.com/emilk/egui). Windows draws it with
Direct3D, the Mac with Metal, Linux with OpenGL. On screen readers it appears like any other
program, through AccessKit.

## How text flows

| Step | Where | On which thread |
|---|---|---|
| Bytes become text. Encoding, line endings and byte order mark are remembered | `text_codec.rs`, `files.rs` | background |
| Text lives in a rope with several cursors and unlimited undo | `buffer.rs` | window |
| Rows are laid out, only those on the screen | `editor.rs` | window |
| Colours are worked out, from the first changed line on | `highlight.rs`, `worker.rs` | background |
| Markdown becomes HTML, is cleaned, and becomes a tree of blocks | `markdown.rs`, `blocks.rs` | background |
| Blocks are laid out, only those on the screen | `preview.rs` | window |
| Unsaved text is copied away while you type | `drafts.rs` | background |

A key press never waits for anything in the background. Workers only care about the newest
request, so fast typing cannot build up a queue.

## Safety

**Files**

* Saving writes a new file next to the old one and then swaps them. If the power fails, you
  have the old text or the new text and never half of one.
* What you didn't edit isn't changed. UTF-8, UTF-16, the byte order mark and LF or CRLF stay
  the way they were found.
* Files that aren't text open read only.
* If another program changes a file, an unedited document follows. An edited one asks.
* Unsaved text survives a crash and is offered at the next start.
* Deleting in the explorer always means the recycle bin.

**Documents from strangers**

* The preview isn't a browser. It draws text, tables and pictures, and there is nothing in it
  that could run a script.
* The HTML inside Markdown goes through an allow list before anything else sees it. An exported
  page contains only what passed.
* Pictures are only loaded from the disk, with a limit on their size. Nothing is loaded from
  the web.
* Characters that hide or reorder text are shown as what they are in the editor.

**The program**

* `nsp-core` forbids `unsafe` code and `nsp-app` denies it. There is one exception of a few
  lines, `macos.rs`: the Finder hands over files through an interface that has no safe version.
* There is no HTTP client in the program. The only socket is a local one, through which a
  second start hands its files to the open window.
* Every dependency is checked against the RustSec database on every push.

## File types

[`filetypes.txt`](../crates/nsp-app/assets/filetypes.txt) lists every type with its colours. The
tabs, the explorer, the icons, the installers, the *Open with* entries and the context menu are
all made from it. A test fails when a type has no name or no icon.

## Themes

A theme is plain data in [`theme.rs`](../crates/nsp-core/src/theme.rs): colours, and for the
glass themes three glows and a gradient. The window paints the glows once behind everything, and
panels are translucent sheets with a bright upper edge. A test checks the contrast of every
theme: 4.5 to 1 for text, 3 to 1 for accents. How everything should look is in
[DESIGN.md](../DESIGN.md).

## Glass

The liquid themes are made of real glass, and so are the menus and dialogs of the other glass
themes. A pane is a callback in the list of shapes, at the place where it lies:

1. What has been painted so far is copied from the screen.
2. The copy is blurred by making it smaller and larger again in steps (dual Kawase), which costs
   about the same for a wide blur as for a narrow one.
3. The pane is drawn from it: bent and split into colours at the edge, tinted, with a rim of light
   and a shadow.

The shaders exist twice, as GLSL and as WGSL, with the same arithmetic. A change to one belongs
into the other. The two were compared on the same window: 0.02 % of the pixels differ visibly.

The page itself is not glass. Its background lies still, so it is worked out from the shapes
instead of being blurred.

| Variable | |
|---|---|
| `NSP_GLASS=on`, `off` | Glass even without a graphics card, or painted glass even with one |
| `NSP_DESKTOP=on`, `off` | Lets the desktop through even if the system can't blur it, or never |

By default there is glass when a graphics card is there, and the desktop shines through on Windows
11 from 22H2 on, on macOS, and on KDE.

## Tests

`cargo test --workspace` runs the core, and also the whole window without a screen: it types,
clicks, drags, saves, closes and restarts the real app through the same events a person makes.

On top of that, every push builds the packages for the three systems, installs them, opens a
file, takes a picture, and removes them again. On Windows this starts from version 1 to check
the upgrade.

## Measured

On a Windows machine of GitHub without a graphics card, by
[the test that runs on every push](../packaging/windows/smoke.ps1), December 2026:

| | Version 1.0.1 | Version 2 |
|---|---|---|
| First start after installing | 8.1 s | 0.4 s |
| Start until the window can be used, median of seven | 472 ms | 361 ms |
| Memory | 113 MB in 7 processes | 97 MB in 1 process |
| Size on the disk | 6.5 MB, and it needs the web view of Windows | 28.8 MB |

One run, one machine. Another run gave 621 and 492 ms. With a graphics card both should be
faster, but that hasn't been measured.

On Linux, four cores, also drawn without a graphics card:

| | |
|---|---|
| Start until the text of a file is on the screen | 0.12 s |
| Processor time in ten seconds without touching it | none |
| Memory | 165 MB, of which 75 MB belong to the app alone |
| Open a file of 100 MB | 0.3 s |
| A key in the middle of that file | 0.8 ms, at worst 2.6 ms |
| Save it | 0.14 s |
| Open 1.6 MB of Markdown with its preview | 1 s |

Nothing was measured on a Mac.

**What the glass costs** without a graphics card, on Linux in a window of 1500 by 950: 10 ms for a
frame of *Miami Sunset*, 15 ms for *Liquid Glass* with painted panes, which is what one gets there,
and 20 ms if real glass is forced. Memory grows by 4 to 8 MB. An idle window draws nothing in any of
them. With a graphics card, on a Mac with an Apple processor, version 2.1 needs 0.45 ms of the
processor for a frame of *Liquid Glass* while the pointer moves, and 0.15 ms for *Miami Sunset*.
Version 2.0 needed 0.33 and 0.11. The card's own time wasn't measured. To repeat it:
`cargo test --release how_long_is_a_frame -- --ignored --nocapture`.

**Without a graphics card** Windows draws in software, for example in virtual machines and on
remote desktops. The drawing library was very slow there, about 300 ms a frame. It is now about
50 ms, thanks to [one changed shader](../vendor/README.md).

## What isn't there

* Math, Mermaid diagrams and PDF export.
* Right to left text in the editor is shown letter by letter, so that a document can't display
  something else than it contains. The preview shows it the way it is read.
* The packages aren't signed.
