# harmo

[![Release](https://img.shields.io/github/v/release/novaculite/harmo)](https://github.com/novaculite/harmo/releases)
[![License: MIT](https://img.shields.io/github/license/novaculite/harmo)](LICENSE)
![Platform: macOS 11+](https://img.shields.io/badge/platform-macOS%2011%2B-lightgrey)

`harmo` is a macOS tool that creates ZIP archives whose file names stay intact on Windows.
Use it from a Finder Quick Action or from the command line.

[Installation](#installation) · [Usage](#usage) · [Troubleshooting](#troubleshooting)

```
macOS built-in compress → Windows   ㅂㅗㄱㅗㅅㅓ.hwp
harmo                   → Windows   보고서.hwp
```

macOS stores file names in Unicode NFD, which splits composed characters such as Korean
Hangul into separate parts. Windows expects NFC, so names from a standard macOS ZIP show up
decomposed or garbled. The name *harmo* comes from Greek ἁρμός, "joint": it puts the pieces back together.

## Features

- **NFC normalization**: converts every path, and the ZIP file name itself, from NFD to NFC.
- **UTF-8 flag**: marks non-ASCII names as UTF-8 in the ZIP header so extractors decode them correctly.
- **Windows-safe names**: fixes forbidden characters, reserved names, trailing spaces and dots, and case-only collisions.
- **No clutter**: leaves out macOS files (`.DS_Store`, `._*`, `__MACOSX`) and lock/cache files (`~$*.docx`, `Thumbs.db`, `desktop.ini`).
- **Fast on media**: already-compressed files (JPG, HEIC, MP4, ZIP, PDF, DOCX, HWPX, …) are stored as-is instead of being compressed again.
- **Long path warning**: warns about entries whose paths may be too long to extract on Windows.
- **Legacy encoding**: optional CP949 file names for older Windows tools that ignore the UTF-8 flag.
- **Finder Quick Action**: compress with a right-click and get a notification when done. The menu name follows the system language (11 languages).

## Installation

### macOS (Homebrew)

Install with [Homebrew](https://brew.sh). The Finder Quick Action is registered automatically.

```sh
brew install --cask novaculite/tap/harmo
```

Requires macOS 11 or later. Universal binary for Apple Silicon and Intel, signed with a Developer ID and notarized by Apple.

## Usage

### Finder

Select files or folders, then **right-click → Quick Actions → Windows-Compatible Zip**.
The ZIP is created next to the selection and selected in Finder, and a notification is posted.

| Selection | Result |
|---|---|
| One item | `<name>.zip` |
| Multiple items | `Archive.zip` (localized) |
| A ZIP with that name already exists | A number is added, e.g. `Archive 2.zip` |

The menu name, default archive name and notifications follow the system language:
English · 한국어 · 日本語 · 简体中文 · 繁體中文 · Deutsch · Français · Español · Italiano · Português · Русский

### Command line

```sh
harmo report                        # → report.zip
harmo a.hwp b.pdf photos            # → Archive.zip
harmo -o ~/Desktop/send.zip docs    # custom output path
harmo -0 photos                     # store only (fastest)
harmo --encoding cp949 docs         # for old Windows tools
```

### Options

```
harmo [options] <file or folder>...

  -o, --output <path>     Path of the ZIP to create
  -0 ... -9               Compression level: 0 = store only, 6 = default, 9 = smallest
      --encoding <enc>    File name encoding: utf-8 (default) or cp949
      --path-limit <n>    Warn about paths longer than n characters (default 200, 0 = off)
  -q, --quiet             Do not print renamed entries and warnings
      --notify            Show completion and errors as macOS notifications
      --reveal            Select the created ZIP in Finder
      --install-service   Register the Finder Quick Action
      --uninstall-service Remove the Finder Quick Action
      --uninstall         Remove the Quick Action and the executable
  -h, --help              Show help
  -V, --version           Show version
```

## Name handling

| Input | Handling |
|---|---|
| Unicode names | Every path normalized to NFC |
| Non-ASCII names | UTF-8 flag (general purpose bit 11) set in the ZIP header, or CP949 with `--encoding cp949` |
| Forbidden characters `< > : " / \ \| ? *` and control characters | Replaced with `_` |
| Trailing spaces and dots | Removed |
| Reserved names `CON` `PRN` `AUX` `NUL` `COM1–9` `LPT1–9` | Prefixed with `_` |
| Names differing only in case | Numbered, e.g. `name (2).ext` |
| Names longer than 255 characters | Shortened, keeping the extension; still unique |
| Paths longer than 200 characters | Warning (Windows may fail to extract them) |
| `.DS_Store`, `._*`, `__MACOSX`, `~$*`, `Thumbs.db`, `desktop.ini`, etc. | Excluded |
| Symbolic links | File links are stored with their target's contents; folder links are skipped |

When a name changes for any reason other than NFC normalization, the original and new names are printed to the terminal.
From Finder, long paths, shortened names and CP949 replacements are shown in a dialog after the ZIP is created.

## Troubleshooting

**The Quick Action does not appear in the menu.**
Enable it in **System Settings → General → Login Items & Extensions → Finder**.

**The menu name did not change after switching the system language.**
Run `harmo --install-service` again.

**No notification banner appears.**
Notifications are posted through Script Editor. Check **System Settings → Notifications → Script Editor** and Focus mode. The created ZIP is selected in Finder either way.

**A "harmo executable not found" alert appears.**
Run `brew reinstall --cask harmo`.

## Uninstall

```sh
brew uninstall --cask --zap harmo
```

This also removes the Quick Action. If you installed without Homebrew, run `harmo --uninstall`.

## License

[MIT](LICENSE)
