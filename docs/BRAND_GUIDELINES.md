# Brand Guidelines — Notepad Super Plus

Version 2.1 · Last updated 2026-12-26

This document governs how the Notepad Super Plus mark, palette and interface conventions are
used. It describes what the repository actually contains today; where something is a
recommendation rather than a shipped rule, it says so.

---

## 1. The mark

### 1.1 What it is

A white notepad with four rings and a handwritten line, in front of a second sheet of frosted
glass, on a rounded square that runs from orange over coral and magenta to violet. A plus sits
in the lower right corner. The notepad says what the app does, the plus is the name, and the
scribble is there because people write with it.

There are two of it, with the same shapes:

| | Tile | Pad | Ink |
|---|---|---|---|
| **Light**, the default | The evening sky, orange to violet | White | Orange to magenta |
| **Dark** | Smoked glass with a trace of the sky in one corner | Smoked glass, a little lighter | The same colours, and they shine |

A thin line of light runs around the edge of both and reaches into the glass.

**No corner has a kink.** A plain rounded corner joins a straight line to a circle, and light that
runs along the edge shows the spot. Every shape of the mark and of the file icons comes from
[`curve.rs`](../tools/icons/src/curve.rs), where the bend grows from zero and fades out again. A
test measures it.

It is the mark of version 1 with the same idea and new clothes. The old artwork is kept in
`assets/icon/v1/` and isn't used anywhere.

### 1.2 Source of truth

The mark is drawn by code: [`tools/icons/src/draw.rs`](../tools/icons/src/draw.rs). Change it
there and run `cargo run -p nsp-icons`, which writes everything below. **Don't edit the exported
files**, the next run overwrites them.

The names below are those of the light mark. The dark one has the same files with `-dark` at the end
of the name.

| File | Use |
|---|---|
| `assets/icon/notepad-super-plus.svg` | Print and web |
| `assets/icon/notepad-super-plus.ico` | The Windows program and its installer, 16 to 256 px |
| `assets/icon/notepad-super-plus.icns` | The Mac app, with the margin Apple asks for |
| `assets/icon/{32,128,256,512,1024}.png` | Everything else |
| `assets/icon/file-types.png` | A sheet with all file icons, to look at |

At 48 px and below a simpler drawing with fewer and thicker lines takes over, with every edge on a
whole pixel. Don't scale a large picture down, use the size that is made for it.

### 1.3 Clear space and minimum size

Keep a quarter of its width free on every side. The smallest size is 16 px.

### 1.4 Never do this

- Don't put another shape, gradient or shadow behind it. It brings its own.
- Don't round its corners a second time.
- Don't recolour, rotate, stretch or outline it.

### 1.5 In the app

People choose between the light mark, the dark one and the one that matches the theme, in
*Settings → Appearance → App icon*. The file icons in the window, the taskbar and the Dock follow while the app
is open. The icon of the closed app and the file icons in the file manager come from the installer
and are the light ones.

It appears in the title bar, on the welcome page and in *Settings → About*. Everything else uses
[Lucide](https://lucide.dev) symbols. A logo on every screen is noise.

### 1.6 File icons

Every type has a page with a turned corner in the colours of its family, a small symbol, and a
white label with its ending: `.md`, `.txt`, `.rs`. The label is what people read first, so it stays
legible at 24 px. At 16 px only the page and the label remain.

By night the page is smoked glass, and the colours of the family are in the symbol, the word and the
line of light. At 24 px and below the label itself has the colour and the word on it is dark.

Types that belong together share colours: Markdown wears the colours of the app, text is slate,
data is amber, and so on. The table is in
[`filetypes.txt`](../crates/nsp-app/assets/filetypes.txt).

---

## 2. Colour

### 2.1 Mark palette

The light mark:

| Role | Hex |
|---|---|
| Start, upper left | `#FFB54A` |
| Coral | `#FF6F4B` |
| Magenta | `#EE3D7C` |
| Violet | `#9A2BB8` |
| Dusk, a glow in the lower right corner | `#4A1BB0` |

The dark mark:

| Role | Hex |
|---|---|
| Smoke, upper left to lower right | `#343842` `#1D2028` `#12141A` `#0B0C11` |
| Ember, a glow in the lower right corner | `#FF4F7D` |
| Ink | `#FFB65C` `#FF5F78` `#D76BFF` |
| Light on the edge | `#A6F1FF` `#FFFFFF` `#CDB4FF` `#FFB0D8` `#FFE2B0` |

### 2.2 Interface colour comes from the theme

Themes are data in [`theme.rs`](../crates/nsp-core/src/theme.rs). Code that draws takes its
colours from there and never writes one down. The same names as in version 1 are used:
backgrounds, text in three strengths, borders, accent, the three status colours, selection, and
the colours of code.

### 2.3 Contrast is tested

A test holds every theme to these limits, and a theme that misses one fails the build:

- **4.5 to 1** for all text on every surface it can land on, for the label of a button, for
  selected text, and for the colours of code
- **3 to 1** for the accent, which also marks the keyboard focus, and for the status colours

Don't lower a limit. Fix the palette.

---

## 3. Glass and gradients

Version 2 has two families of glass. The eight liquid themes are described in
[DESIGN.md](../DESIGN.md), together with buttons, sizes and movement. The twelve themes that glow
share this recipe:

1. **A sky.** Near black, or near white in the light ones, with three large soft glows in the
   corners. It is painted once behind the whole window.
2. **Sheets of glass.** Panels let the sky through. Each has a fine bright line where light
   would catch the upper edge.
3. **One gradient.** Two or three neighbouring colours, for what is active: the chosen view, the
   main button, the marker of the open tab, a ticked box.

Rules that keep it calm:

- The gradient is for the one thing that matters on a surface. Two gradient buttons next to each
  other are one too many.
- Text never sits on a glow without a sheet between them.
- The page you write on is the quietest place in the window.

The ten themes of version 1 are still there, flat and unchanged, for everyone who prefers them.

| Liquid glass | Glass, dark | Glass, light | Classic |
|---|---|---|---|
| Liquid Glass, Liquid Glass Light, Claret, Claret Night, Tide, Dusk, Lagoon, Prism | Miami Sunset, Aurora, Ocean Glass, Ultraviolet, Emerald Mist, Rose Quartz, Golden Hour, Graphite | Daybreak, Glacier, Lilac Cloud, Mint Paper | Apple Dark, Apple Light, Midnight Blue, GitHub, Nord, Catppuccin, Everforest, Solarized Light, Minimal Monochrome, High Contrast |

---

## 4. Typography

**Inter** for the interface and the preview, **Cascadia Code** or **JetBrains Mono** for code. All
three are part of the program, so the app looks the same everywhere, and any installed font can be
chosen for code instead. Scripts that they don't have, such as Bangla, Arabic or Japanese, use the
fonts of the system.

---

## 5. Shape and motion

The tile of the mark and everything in the app have the same kind of corner: one that bends
gradually and has no kink where it begins. Use it around the app as well, in Figma with *Corner
smoothing* at 60 %, in CSS with `corner-shape: squircle` where the browser knows it.

Sizes and movement are in [DESIGN.md](../DESIGN.md#steps). Nothing moves by itself.

---

## 6. Voice

Free and open source. No accounts, no paid tier, no telemetry, and the copy says so plainly.

Say what the app does, not how excellent it is. Avoid "pro", "upgrade" and "unlock", which sound
as if something were held back. When something goes wrong, say what happened and what to do next.

---

## 7. Adding a theme

1. Add it to `theme.rs`, next to one that is close to it.
2. Run `cargo test -p nsp-core theme` and fix the palette until it passes.
3. Look at it: `cargo run -- docs/BRAND_GUIDELINES.md`.

It then appears in every menu. **Earn the slot:** a new theme should be something that none of
the others is.
