# Pictures of the app

Used by the [README](../../README.md). All show the same small project, *Night train*, which is in
this folder.

| File | Shows | Theme |
|---|---|---|
| `themes/*.webp` | Text and preview side by side, once in each of the 30 themes | The file name is the `id` in [`theme.rs`](../../crates/nsp-core/src/theme.rs) |
| `desktop.webp`, `desktop-light.webp` | The window with a picture behind it that shines through | Liquid Glass, Liquid Glass Light |
| `one-window.webp` | Strips from the twelve themes that glow, put together | All twelve |
| `menus.webp` | The six ways of the side menu | Lagoon |
| `menu.webp` | The settings of the side menu | Lagoon |
| `icons.webp` | The logo and some file icons, light and dark | |
| `icons-dark.webp` | The window with the dark icons | Prism |
| `welcome.webp` | The start page | Claret |
| `code.webp` | A Python file | Tide |
| `find.webp` | Find and replace | Lagoon |
| `search.webp` | Search in a folder | Liquid Glass |
| `outline.webp` | The outline and the preview | Prism |
| `palette.webp` | The command palette | Rose Quartz |
| `settings.webp` | The settings | Liquid Glass Light |
| `export.webp` | The export dialog | Claret Night |

## Taking new ones

On a Mac or on Windows the app takes them by itself, without opening a window:

```sh
NSP_SCENES=assets/screenshots/scenes/themes.txt NSP_PICTURES=/tmp/pictures \
    cargo test --release -p notepad-super-plus pictures -- --ignored
```

A window of 1240 by 800 is painted at twice the resolution, with the same painter and the same glass
as on the screen. On a Mac the three buttons of the window are added, because the system draws
those. `NSP_DESKTOP=on` makes the window as clear as it is over a desktop, `NSP_PROJECT` opens
another folder.

A scene is a list of words, one in each line:

| Word | Does |
|---|---|
| `theme ID`, `menu ID`, `icon ID` | Picks a theme, a way of the side menu, or the light or dark icons |
| `open FILE` | Opens a file of the project |
| `view source`, `preview`, `split` | Shows the document that way |
| `size W H`, `scale N` | Changes the window |
| `key cmd+shift+P`, `type TEXT` | Uses the keyboard |
| `over NAME`, `click NAME`, `point X Y`, `away` | Moves the pointer. `NAME#1` is the second one with that name |
| `say TEXT` | Puts a message into the status bar |
| `wait N` | Lets N frames pass |
| `take NAME` | Saves `NAME.png` |

After that the corners were rounded, a thin edge was added so that light windows stand out on a
white page, and they were saved as WebP. Use a real document with real prose, and no personal paths
or names. A new theme needs a line in `scenes/themes.txt`, a picture in `themes/` and a place in the
README.
