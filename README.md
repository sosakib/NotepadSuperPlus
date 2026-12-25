<div align="center">

<picture>
<source media="(prefers-color-scheme: dark)" srcset="assets/branding/notepad-super-plus-256-dark.png">
<img src="assets/branding/notepad-super-plus-256.png" alt="" width="128" height="128">
</picture>

# Notepad Super Plus

**A fast, beautiful home for Markdown, notes and code.**

Native on Windows, macOS and Linux. No accounts, no telemetry, no network.

[![CI](https://github.com/sosakib/NotepadSuperPlus/actions/workflows/ci.yml/badge.svg)](https://github.com/sosakib/NotepadSuperPlus/actions/workflows/ci.yml)
[![Newest release](https://img.shields.io/github/v/release/sosakib/NotepadSuperPlus?label=release&color=a42bb0)](https://github.com/sosakib/NotepadSuperPlus/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-ec3a7d.svg)](LICENSE)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-ff6b4a.svg)](docs/22_Rust_Rewrite.md)

[**Download**](https://github.com/sosakib/NotepadSuperPlus/releases) ·
[Install](docs/INSTALL.md) ·
[Themes](#themes) ·
[What's new](CHANGELOG.md) ·
[Contribute](CONTRIBUTING.md)

<img src="assets/screenshots/desktop.webp" alt="The app as dark glass over warm, flowing colours, which shine through its panels. A travel plan in Markdown on the left, its preview on the right" width="900">

</div>

## Why

Many editors that look good are web pages in a window, and take their time. Many that are fast
look their age. This one is a single native program, written in Rust, that is there at once and
is a pleasure to look at.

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
- Any file of the folder a few letters away (`Ctrl+P`), and every command as well (`Ctrl+Shift+P`)
- An outline of the document
- Open tabs, places and the folder come back at the next start

**Looking good**

- Thirty themes, eight of them of real glass that bends the light behind it
- A light and a dark icon, for the app and for its files
- Corners that bend gradually and fit into each other, as on Apple's devices
- A light that runs round every panel, in the colour of the theme
- A side menu with a lens that follows your pointer, and five other ways if you like one better

**Looking after your files**

- Encoding, byte order mark and line endings stay the way they were found
- Saving can't leave half a file behind, not even when the power fails
- Unsaved text survives a crash
- When another program changes a file, you are asked before anything is lost

**Keeping to itself**

- No network connections at all: no update check, no telemetry, no pictures from the web
- The preview isn't a browser. A document can't run anything

On a Mac, use `⌘` instead of `Ctrl`.

## A look around

<table>
<tr>
<td width="50%"><a href="assets/screenshots/welcome.webp"><img src="assets/screenshots/welcome.webp" alt="The start page, with recent files and shortcuts"></a><br><b>Start</b><br><sub>Recent files and the shortcuts worth knowing</sub></td>
<td width="50%"><a href="assets/screenshots/code.webp"><img src="assets/screenshots/code.webp" alt="A Python file with coloured code, beside a folder with files of many types"></a><br><b>Code</b><br><sub>About 200 languages</sub></td>
</tr>
<tr>
<td width="50%"><a href="assets/screenshots/find.webp"><img src="assets/screenshots/find.webp" alt="A search card over the text, with every match marked"></a><br><b>Find and replace</b><br><sub>Regular expressions, whole words, all at once</sub></td>
<td width="50%"><a href="assets/screenshots/search.webp"><img src="assets/screenshots/search.webp" alt="Matches from five files, grouped by file"></a><br><b>Search a folder</b><br><sub>Results while you type</sub></td>
</tr>
<tr>
<td width="50%"><a href="assets/screenshots/outline.webp"><img src="assets/screenshots/outline.webp" alt="The headings of a document beside its preview"></a><br><b>Outline</b><br><sub>Jump to any heading</sub></td>
<td width="50%"><a href="assets/screenshots/palette.webp"><img src="assets/screenshots/palette.webp" alt="A list of commands with their shortcuts"></a><br><b>Command palette</b><br><sub>Every command, a few letters away</sub></td>
</tr>
<tr>
<td width="50%"><a href="assets/screenshots/settings.webp"><img src="assets/screenshots/settings.webp" alt="The settings, with a small picture of each theme"></a><br><b>Settings</b><br><sub>Themes, side menu, fonts and shortcuts. Saved as you go</sub></td>
<td width="50%"><a href="assets/screenshots/export.webp"><img src="assets/screenshots/export.webp" alt="Three choices: web page, Markdown, plain text"></a><br><b>Export</b><br><sub>A web page in a single file</sub></td>
</tr>
</table>

## The side menu

It shows where you are, and you choose how: *Settings → Side menu*. All of them stand still with
*Reduce motion*, and the names can be switched off.

<img src="assets/screenshots/menus.webp" alt="The side menu six times: with a lens, a brighter lens, a ball, a line of light with a bulge, a lamp, and a button that sits in the edge" width="900">

## Themes

There are 30: eight of liquid glass, twelve that glow, and the ten calm classics of version 1. The
contrast of every one is measured by a test. *Match the system* follows the light and dark setting
of your computer with *Liquid Glass* and *Liquid Glass Light*. Click a picture to see it in full size.

### Liquid glass

Real glass. It blurs and bends what lies below it, so text melts away under the bars as it
scrolls. On Windows 11, macOS and KDE the desktop shines through the window. Without a graphics
card, or with *Reduce transparency*, the same look is painted in solid colours.

<table>
<tr>
<td width="33%"><a href="assets/screenshots/themes/liquid-glass.webp"><img src="assets/screenshots/themes/liquid-glass.webp" alt="The app in the theme Liquid Glass"></a><br><b>Liquid Glass</b><br><sub>Clear glass that bends the light behind it</sub></td>
<td width="33%"><a href="assets/screenshots/themes/liquid-glass-light.webp"><img src="assets/screenshots/themes/liquid-glass-light.webp" alt="The app in the theme Liquid Glass Light"></a><br><b>Liquid Glass Light</b><br><sub>The same clear glass on a bright day</sub></td>
<td width="33%"><a href="assets/screenshots/themes/claret.webp"><img src="assets/screenshots/themes/claret.webp" alt="The app in the theme Claret"></a><br><b>Claret</b><br><sub>Rose glass in a warm room, all in one hue</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/claret-night.webp"><img src="assets/screenshots/themes/claret-night.webp" alt="The app in the theme Claret Night"></a><br><b>Claret Night</b><br><sub>The same room after dark</sub></td>
<td width="33%"><a href="assets/screenshots/themes/tide.webp"><img src="assets/screenshots/themes/tide.webp" alt="The app in the theme Tide"></a><br><b>Tide</b><br><sub>Sea glass by a bright window</sub></td>
<td width="33%"><a href="assets/screenshots/themes/dusk.webp"><img src="assets/screenshots/themes/dusk.webp" alt="The app in the theme Dusk"></a><br><b>Dusk</b><br><sub>Deep blue glass for late hours</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/lagoon.webp"><img src="assets/screenshots/themes/lagoon.webp" alt="The app in the theme Lagoon"></a><br><b>Lagoon</b><br><sub>Deep teal glass with a mint glow</sub></td>
<td width="33%"><a href="assets/screenshots/themes/prism.webp"><img src="assets/screenshots/themes/prism.webp" alt="The app in the theme Prism"></a><br><b>Prism</b><br><sub>Black glass with a silver glow</sub></td>
</tr>
</table>

<div align="center">
<a href="assets/screenshots/desktop-light.webp"><img src="assets/screenshots/desktop-light.webp" alt="Liquid Glass Light over soft waves of pink and blue. The panels are bright and frosted, and the colours come through" width="900"></a>
<br><sub>Liquid Glass Light</sub>
</div>

### Glow

<div align="center">
<img src="assets/screenshots/one-window.webp" alt="One window cut into twelve slanted strips, each in another theme" width="900">
</div>
<br>

<table>
<tr>
<td width="33%"><a href="assets/screenshots/themes/miami-sunset.webp"><img src="assets/screenshots/themes/miami-sunset.webp" alt="The app in the theme Miami Sunset"></a><br><b>Miami Sunset</b><br><sub>Orange to pink over deep plum</sub></td>
<td width="33%"><a href="assets/screenshots/themes/aurora.webp"><img src="assets/screenshots/themes/aurora.webp" alt="The app in the theme Aurora"></a><br><b>Aurora</b><br><sub>Teal to violet over midnight</sub></td>
<td width="33%"><a href="assets/screenshots/themes/ocean-glass.webp"><img src="assets/screenshots/themes/ocean-glass.webp" alt="The app in the theme Ocean Glass"></a><br><b>Ocean Glass</b><br><sub>Azure to cyan over deep navy</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/ultraviolet.webp"><img src="assets/screenshots/themes/ultraviolet.webp" alt="The app in the theme Ultraviolet"></a><br><b>Ultraviolet</b><br><sub>Violet to magenta over ink</sub></td>
<td width="33%"><a href="assets/screenshots/themes/emerald-mist.webp"><img src="assets/screenshots/themes/emerald-mist.webp" alt="The app in the theme Emerald Mist"></a><br><b>Emerald Mist</b><br><sub>Green to lime over dark forest</sub></td>
<td width="33%"><a href="assets/screenshots/themes/rose-quartz.webp"><img src="assets/screenshots/themes/rose-quartz.webp" alt="The app in the theme Rose Quartz"></a><br><b>Rose Quartz</b><br><sub>Pink to peach over wine</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/golden-hour.webp"><img src="assets/screenshots/themes/golden-hour.webp" alt="The app in the theme Golden Hour"></a><br><b>Golden Hour</b><br><sub>Amber to coral over warm umber</sub></td>
<td width="33%"><a href="assets/screenshots/themes/graphite.webp"><img src="assets/screenshots/themes/graphite.webp" alt="The app in the theme Graphite"></a><br><b>Graphite</b><br><sub>Silver over near black</sub></td>
<td width="33%"><a href="assets/screenshots/themes/daybreak.webp"><img src="assets/screenshots/themes/daybreak.webp" alt="The app in the theme Daybreak"></a><br><b>Daybreak</b><br><sub>Peach and pink light glass</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/glacier.webp"><img src="assets/screenshots/themes/glacier.webp" alt="The app in the theme Glacier"></a><br><b>Glacier</b><br><sub>Ice blue light glass</sub></td>
<td width="33%"><a href="assets/screenshots/themes/lilac-cloud.webp"><img src="assets/screenshots/themes/lilac-cloud.webp" alt="The app in the theme Lilac Cloud"></a><br><b>Lilac Cloud</b><br><sub>Violet and rose light glass</sub></td>
<td width="33%"><a href="assets/screenshots/themes/mint-paper.webp"><img src="assets/screenshots/themes/mint-paper.webp" alt="The app in the theme Mint Paper"></a><br><b>Mint Paper</b><br><sub>Soft green light glass</sub></td>
</tr>
</table>

### Classics

<details>
<summary>Show the ten themes of version 1</summary>
<br>

<table>
<tr>
<td width="33%"><a href="assets/screenshots/themes/apple-dark.webp"><img src="assets/screenshots/themes/apple-dark.webp" alt="The app in the theme Apple Dark"></a><br><b>Apple Dark</b><br><sub>Refined navy and slate dark mode</sub></td>
<td width="33%"><a href="assets/screenshots/themes/apple-light.webp"><img src="assets/screenshots/themes/apple-light.webp" alt="The app in the theme Apple Light"></a><br><b>Apple Light</b><br><sub>Clean, crisp light aesthetic</sub></td>
<td width="33%"><a href="assets/screenshots/themes/midnight-blue.webp"><img src="assets/screenshots/themes/midnight-blue.webp" alt="The app in the theme Midnight Blue"></a><br><b>Midnight Blue</b><br><sub>Deep blue developer theme</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/github.webp"><img src="assets/screenshots/themes/github.webp" alt="The app in the theme GitHub Inspired"></a><br><b>GitHub Inspired</b><br><sub>Professional documentation palette</sub></td>
<td width="33%"><a href="assets/screenshots/themes/nord.webp"><img src="assets/screenshots/themes/nord.webp" alt="The app in the theme Nord Inspired"></a><br><b>Nord Inspired</b><br><sub>Cool arctic dark mode</sub></td>
<td width="33%"><a href="assets/screenshots/themes/catppuccin.webp"><img src="assets/screenshots/themes/catppuccin.webp" alt="The app in the theme Catppuccin Inspired"></a><br><b>Catppuccin Inspired</b><br><sub>Soft pastel aesthetic</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/everforest.webp"><img src="assets/screenshots/themes/everforest.webp" alt="The app in the theme Everforest"></a><br><b>Everforest</b><br><sub>Warm forest greens, easy at night</sub></td>
<td width="33%"><a href="assets/screenshots/themes/solarized-light.webp"><img src="assets/screenshots/themes/solarized-light.webp" alt="The app in the theme Solarized Light"></a><br><b>Solarized Light</b><br><sub>Warm paper tones for bright rooms</sub></td>
<td width="33%"><a href="assets/screenshots/themes/monochrome.webp"><img src="assets/screenshots/themes/monochrome.webp" alt="The app in the theme Minimal Monochrome"></a><br><b>Minimal Monochrome</b><br><sub>No colour but your text</sub></td>
</tr>
<tr>
<td width="33%"><a href="assets/screenshots/themes/high-contrast.webp"><img src="assets/screenshots/themes/high-contrast.webp" alt="The app in the theme High Contrast"></a><br><b>High Contrast</b><br><sub>The strongest contrast there is</sub></td>
</tr>
</table>

</details>

## An icon for every file

Each of about ninety file types has its own icon with its ending on it, in the app and in the file
manager of your system. The app offers itself for all of them and never takes one away from the
program that opens it now.

The logo and these icons exist twice, for the day and for the night. *Settings → Appearance → App
icon* decides which ones the app wears: the light ones, the dark ones, or those that match the theme.
The icons in your file manager are the light ones.

<div align="center">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="assets/icon/file-types-dark.png">
<img src="assets/icon/file-types.png" alt="Icons for md, txt, json, html, css, js, rs, py and many more" width="820">
</picture>
</div>

<div align="center">
<br>
<img src="assets/screenshots/icons-dark.webp" alt="The app in the theme Prism with the dark icons, in the title bar, on the tabs and in the list of files" width="900">
<br><sub>The dark icons in Prism</sub>
</div>

## Build it

With [Rust](https://rustup.rs) installed:

```sh
cargo run --release -- README.md
```

What each system needs besides, and how the packages are made, is in [docs/BUILD.md](docs/BUILD.md).
How the program works inside is in [docs/22_Rust_Rewrite.md](docs/22_Rust_Rewrite.md), and why it
looks the way it does in [DESIGN.md](DESIGN.md).

```
crates/nsp-core   files, text, Markdown, search. No window, no unsafe code
crates/nsp-glass  the glass: blur, bending and light on the graphics card
crates/nsp-app    the window
tools/            draws the icons and builds the packages
packaging/        installers, and a test that uses them
vendor/           one drawing library with a small fix, explained in its README
```

## Contributing

Bug reports and pull requests are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md). Questions go to
[SUPPORT.md](SUPPORT.md), security problems to [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). The fonts are [Inter](crates/nsp-app/assets/fonts/Inter-OFL.txt),
[Cascadia Code](crates/nsp-app/assets/fonts/CascadiaCode-OFL.txt) and
[JetBrains Mono](crates/nsp-app/assets/fonts/JetBrainsMono-OFL.txt), the symbols are
[Lucide](crates/nsp-app/assets/fonts/Lucide-LICENSE.txt).
