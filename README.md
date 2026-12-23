<div align="center">

<img src="assets/branding/notepad-super-plus-256.png" alt="" width="128" height="128">

# Notepad Super Plus

**A fast, beautiful home for Markdown, notes and code.**

Native on Windows, macOS and Linux. No accounts, no telemetry, no network.

[![CI](https://github.com/sosakib/NotepadSuperPlus/actions/workflows/ci.yml/badge.svg)](https://github.com/sosakib/NotepadSuperPlus/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-ec3a7d.svg)](LICENSE)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-ff6b4a.svg)](docs/22_Rust_Rewrite.md)

[**Download**](https://github.com/sosakib/NotepadSuperPlus/releases) ·
[Install](docs/INSTALL.md) ·
[What's new in 2.0](docs/RELEASE_NOTES.md) ·
[Contribute](CONTRIBUTING.md)

<img src="assets/screenshots/split-view.webp" alt="A travel plan in Markdown on the left and its preview on the right, on a dark background that glows orange and violet" width="900">

</div>

## Why

Many editors that look good are web pages in a window, and take their time. Many that are fast
look their age. This one is a single native program, written in Rust, that is there at once and
is a pleasure to look at.

@MEASURED@

## What it does

**Writing**

- Text, preview, or both side by side and in step (`Ctrl+1`, `Ctrl+2`, `Ctrl+3`)
- GitHub flavoured Markdown: tables, task lists, footnotes, alerts, pictures from the disk
- Code in about 200 languages, coloured in the editor and in the preview
- Several cursors, folding, find and replace with regular expressions, unlimited undo
- Export as a web page that needs nothing else, as Markdown, or as plain text

**Finding your way**

- An explorer for folders, with creating, renaming, duplicating and moving to the recycle bin
- Search in a whole folder while you type, which respects `.gitignore`
- An outline of the document, and a palette with every command (`Ctrl+Shift+P`)
- Open tabs, places and the folder come back at the next start

**Looking after your files**

- Encoding, byte order mark and line endings stay the way they were found
- Saving can't leave half a file behind, not even when the power fails
- Unsaved text survives a crash
- When another program changes a file, you are asked before anything is lost

**Keeping to itself**

- No network connections at all: no update check, no telemetry, no pictures from the web
- The preview isn't a browser. A document can't run anything

On a Mac, use `⌘` instead of `Ctrl`.

## Themes

Twelve themes of glass and light, eight dark and four bright, and the ten calm classics of
version 1. The contrast of every one is measured by a test. *Match the system* follows the light
and dark setting of your computer.

<table>
<tr>
<td width="50%"><img src="assets/screenshots/preview.webp" alt="The preview alone, on dark teal"><br><sub><b>Aurora</b></sub></td>
<td width="50%"><img src="assets/screenshots/light.webp" alt="Text and preview, on warm white"><br><sub><b>Daybreak</b></sub></td>
</tr>
<tr>
<td><img src="assets/screenshots/code.webp" alt="A Python file, on deep blue"><br><sub><b>Ocean Glass</b></sub></td>
<td><img src="assets/screenshots/search.webp" alt="Search results from several files, on dark green"><br><sub><b>Emerald Mist</b></sub></td>
</tr>
<tr>
<td><img src="assets/screenshots/themes.webp" alt="The theme menu, on violet"><br><sub><b>Ultraviolet</b></sub></td>
<td><img src="assets/screenshots/palette.webp" alt="The command palette, on dark rose"><br><sub><b>Rose Quartz</b></sub></td>
</tr>
</table>

## An icon for every file

Each of about ninety file types has its own icon with its ending on it, in the app and in the file
manager of your system. The app offers itself for all of them and never takes one away from the
program that opens it now.

<div align="center">
<img src="assets/icon/file-types.png" alt="Icons for md, txt, json, html, css, js, rs, py and many more" width="820">
</div>

## Build it

With [Rust](https://rustup.rs) installed:

```sh
cargo run --release -- README.md
```

What each system needs besides, and how the packages are made, is in [docs/BUILD.md](docs/BUILD.md).
How the program works inside is in [docs/22_Rust_Rewrite.md](docs/22_Rust_Rewrite.md).

```
crates/nsp-core   files, text, Markdown, search. No window, no unsafe code
crates/nsp-app    the window
tools/            draws the icons and builds the packages
packaging/        installers, and a test that uses them
```

## Contributing

Bug reports and pull requests are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md). Questions go to
[SUPPORT.md](SUPPORT.md), security problems to [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). The fonts are [Inter](crates/nsp-app/assets/fonts/Inter-OFL.txt),
[Cascadia Code](crates/nsp-app/assets/fonts/CascadiaCode-OFL.txt) and
[JetBrains Mono](crates/nsp-app/assets/fonts/JetBrainsMono-OFL.txt), the symbols are
[Lucide](crates/nsp-app/assets/fonts/Lucide-LICENSE.txt).
