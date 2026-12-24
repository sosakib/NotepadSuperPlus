# Notepad Super Plus 2.0.0

**A new program with a new look, for Windows, macOS and Linux.** MIT licensed.

Version 1 was a web page in a window. Version 2 is written in Rust from top to bottom and draws
its own interface. It starts sooner, uses a little less memory, and stays quick in files of a
hundred megabytes. [What was measured](https://github.com/sosakib/NotepadSuperPlus/blob/main/docs/22_Rust_Rewrite.md#measured)

![The app as dark glass over an evening sky](https://github.com/sosakib/NotepadSuperPlus/raw/v2.0.0/assets/screenshots/desktop.webp)

## New

**Liquid glass.** Six themes made of real glass, which blurs and bends what lies below it. On
Windows 11, macOS and KDE your desktop shines through the window. Pick one with the palette button
at the lower left.

**Twelve themes that glow,** eight dark and four light. The ten themes of version 1 are still there.

![One window in twelve themes](https://github.com/sosakib/NotepadSuperPlus/raw/v2.0.0/assets/screenshots/one-window.webp)

**The icons.** A new logo, and an icon for each of about ninety file types with its ending on it,
so `.md`, `.txt` and `.rs` can be told apart at a glance. In the app and in your file manager.

**Any file, a few letters away.** Press `Ctrl+P`, or `⌘P` on a Mac.

**macOS and Linux.** With the same features as on Windows.

**Your text is safer.** Unsaved text survives a crash. Saving never leaves half a file behind.

## Updating from version 1

Run the setup program. It takes the place of version 1 and keeps your settings, recent files and
open tabs. If you installed the MSI, remove it first in *Settings → Apps*.

## Good to know

| | |
|---|---|
| **The packages aren't signed** | Windows and macOS warn at the first start. [What to do](https://github.com/sosakib/NotepadSuperPlus/blob/main/docs/INSTALL.md#the-warning-at-the-first-start) |
| **Glass needs a graphics card** | Without one the same look is painted, without blur |
| **No math, no Mermaid, no PDF export** | They aren't written yet |
| **Right to left text** | The editor shows it letter by letter. The preview shows it correctly |
| **There is no MSI any more** | `…-setup.exe /S` installs without questions |

## Which file

| System | File |
|---|---|
| Windows 10 or 11 | `…-windows-x64-setup.exe` |
| macOS 11 or later | `…-macos-universal.dmg` |
| Debian, Ubuntu, Mint | `…_amd64.deb` |
| Other Linux | `….AppImage` |

`SHA256SUMS.txt` has the checksums. More in the
[install guide](https://github.com/sosakib/NotepadSuperPlus/blob/main/docs/INSTALL.md), and
everything that changed in the
[changelog](https://github.com/sosakib/NotepadSuperPlus/blob/main/CHANGELOG.md).
