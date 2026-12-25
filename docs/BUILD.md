# Building

Everything is Rust. There is no Node, no web view and no other toolchain.

## What you need

| System | Besides [Rust](https://rustup.rs) |
|---|---|
| Windows 10 or 11 | The C++ workload of the Visual Studio Build Tools, for the linker |
| macOS 11 or later | `xcode-select --install` |
| Linux | A C compiler. To run it: `libxkbcommon-x11-0 libegl1 libgl1` (installed on every desktop) |

`rust-toolchain.toml` picks the right compiler by itself.

## Run and test

```sh
cargo run -- README.md        # start it with a file
cargo test --workspace        # every test, the window included
cargo clippy --workspace --all-targets
cargo fmt --all
```

To keep a trial run away from your own settings, point it at another folder:

```sh
NSP_DATA_DIR=/tmp/nsp cargo run
```

`NSP_LOG=debug` prints what it is doing. The text of documents is never logged.

## Build the packages

```sh
cargo build --release
cargo run --release -p nsp-package -- linux     # or windows, or macos
```

The results are in `dist/`:

| System | Files | Also needed |
|---|---|---|
| Windows | `…-setup.exe`, `…-portable.zip` | [NSIS](https://nsis.sourceforge.io) 3 |
| macOS | `….dmg` | nothing |
| Linux | `….deb`, `….tar.gz`, `….AppImage` | `dpkg-deb`. For the AppImage, `APPIMAGETOOL` and `APPIMAGE_RUNTIME` name the tool and its runtime |

The Mac package holds one program for both kinds of processor when it is built the way
[`package.yml`](../.github/workflows/package.yml) does it.

Each system has a smoke test in `packaging/` that installs the package, opens a file with it,
takes a picture of the screen and removes it again. **They install and remove the real app for
the current user**, so run them on a spare machine. The workflows run them for every change.

## Icons

```sh
cargo run -p nsp-icons                      # redraw everything under assets/
cargo run -p nsp-icons -- one md 256 a.png  # one file type, with `dark` at the end for the night
cargo run -p nsp-icons -- all icons         # every file type, light and dark
```

The icons are drawn by code in [`tools/icons`](../tools/icons). To add a file type, add its
extension to [`filetypes.txt`](../crates/nsp-app/assets/filetypes.txt) and give it a name in
[`types.rs`](../tools/package/src/types.rs). The editor, the icons, the installers and the
menus all read that one list.
