# Installing

Get the newest version from the [Releases page](https://github.com/sosakib/NotepadSuperPlus/releases).

| System | File |
|---|---|
| Windows 10 or 11, 64 bit | `…-windows-x64-setup.exe`, or `…-portable.zip` to run it without installing |
| macOS 11 or later, Intel and Apple | `…-macos-universal.dmg` |
| Debian, Ubuntu, Mint | `…_amd64.deb` |
| Any other Linux, 64 bit | `….AppImage`, or `….tar.gz` with an install script |

## The warning at the first start

The packages are **not signed yet**, because certificates cost money every year. Windows and
macOS warn about every unsigned program, whatever is in it.

* **Windows:** choose *More info*, then *Run anyway*.
* **macOS:** open the app once, close the message, then choose *Open Anyway* under
  *System Settings → Privacy & Security*.

To make sure that a download is the published one, compare it with `SHA256SUMS.txt`:

```powershell
Get-FileHash .\notepad-super-plus-2.1.0-windows-x64-setup.exe
```

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing     # Linux
shasum -a 256 notepad-super-plus-*.dmg           # macOS
```

## Windows

The setup program installs for you alone and never asks for an administrator. If version 1 is
installed it takes its place, and **your settings, recent files and open tabs are kept**. (The
MSI of version 1 has to be removed by hand. There is no MSI any more. For unattended
installation run the setup program with `/S`.)

It gives every supported file type its own icon and offers the app under *Open with*. It
**doesn't take a type away** from the program that opens it now. To hand one over, use
*Settings → Apps → Default apps*. Files that no program opens yet open in this one.

There is also an entry in the context menu of files. Windows 11 keeps it under *Show more
options*.

To remove the app use *Settings → Apps*. Settings stay in `%APPDATA%\app.notepadsuperplus`.

## macOS

Open the disk image and drag the app to *Applications*. To open all files of a type with it,
select one, press ⌘I, choose the app under *Open with* and press *Change All*. From then on
these files also show its icon.

Settings are in `~/Library/Application Support/app.notepadsuperplus`.

## Linux

```sh
sudo apt install ./notepad-super-plus_2.1.0_amd64.deb
```

or, without root, with the archive:

```sh
tar xf notepad-super-plus-2.1.0-linux-x86_64.tar.gz
cd notepad-super-plus-2.1.0-linux-x86_64
./install.sh             # to ~/.local
./install.sh --remove    # and away again
```

or make the AppImage executable and start it.

On Linux an icon belongs to a file type and not to a program. While the package is installed,
the new icons therefore show for these types everywhere, unless your icon theme has its own.

Settings are in `~/.local/share/app.notepadsuperplus`.

## Privacy

The app makes no network connections. There is no update check, no telemetry and no crash
reporter, and the preview doesn't load pictures from the web.
