# Notepad Super Plus 2.0.0

**A new program with a new look, for Windows, macOS and Linux.** MIT licensed.

Version 1 was a web page in a window. Version 2 is written in Rust from top to bottom and draws
its own interface. It starts sooner, uses a little less memory, and stays quick in files of a
hundred megabytes. [What was measured](https://github.com/sosakib/NotepadSuperPlus/blob/main/docs/22_Rust_Rewrite.md#measured)

![One window in twelve themes](https://github.com/sosakib/NotepadSuperPlus/raw/v2.0.0/assets/screenshots/one-window.webp)

## New

**The look.** Twelve glass themes with glowing backgrounds, translucent panels and gradients:
eight dark, four light. The ten themes of version 1 are still there.

**The icons.** A new logo, and an icon for each of about ninety file types with its ending on it,
so `.md`, `.txt` and `.rs` can be told apart at a glance. In the app and in your file manager.

**macOS and Linux.** With the same features as on Windows.

**Your text is safer.** Unsaved text survives a crash. Saving never leaves half a file behind.

## Updating from version 1

Run the setup program. It takes the place of version 1 and keeps your settings, recent files and
open tabs. If you installed the MSI, remove it first in *Settings → Apps*.

## Good to know

| | |
|---|---|
| **The packages aren't signed** | Windows and macOS warn at the first start. [What to do](https://github.com/sosakib/NotepadSuperPlus/blob/main/docs/INSTALL.md#the-warning-at-the-first-start) |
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
