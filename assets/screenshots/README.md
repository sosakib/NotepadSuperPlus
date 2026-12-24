# Pictures of the app

Used by the [README](../../README.md). All show version 2 in a window of 1180 by 760 points, at
twice the resolution, with the same small project open.

| File | Shows | Theme |
|---|---|---|
| `themes/*.webp` | Text and preview side by side, once in each of the 28 themes | The file name is the `id` in [`theme.rs`](../../crates/nsp-core/src/theme.rs) |
| `desktop.webp`, `desktop-light.webp` | The window on a desktop that shines through it. The sky is drawn by a script | Liquid Glass, Liquid Glass Light |
| `one-window.webp` | Strips from the twelve themes that glow, put together | All twelve |
| `welcome.webp` | The start page | Claret |
| `code.webp` | A Python file | Tide |
| `find.webp` | Find and replace | Dusk |
| `search.webp` | Search in a folder | Liquid Glass |
| `outline.webp` | The outline and the preview | Aurora |
| `palette.webp` | The command palette | Rose Quartz |
| `settings.webp` | The settings | Liquid Glass Light |
| `export.webp` | The export dialog | Claret Night |

They were taken on Linux with real glass (`NSP_GLASS=on`).

For new ones: the same size and the same project, a real document with real prose, and no personal
paths or names. A new theme needs a picture in `themes/` and a place in the README. The corners are
rounded and have a thin edge, so that light windows stand out on a white page.
