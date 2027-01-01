<p align="center"><img src="assets/icon-128.png" width="104" alt="Bollino logo"></p>

<h1 align="center">Bollino</h1>

<p align="center"><b>An audio tag editor for Linux, Windows and macOS.</b><br>
Written in Rust. <i>Bollino</i> is Italian for sticker: the one in the middle of a record.</p>

<p align="center">
  <a href="https://github.com/echidistanti/bollino/releases/latest"><img src="https://img.shields.io/github/v/release/echidistanti/bollino?label=version&color=b3262e" alt="Latest release"></a>
  <a href="https://github.com/echidistanti/bollino/releases"><img src="https://img.shields.io/github/downloads/echidistanti/bollino/total?label=downloads&color=b3262e" alt="Total downloads"></a>
  <a href="https://github.com/echidistanti/bollino/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/echidistanti/bollino/ci.yml?branch=main&label=CI&color=b3262e" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20Windows%20%7C%20macOS-b3262e" alt="Linux, Windows and macOS">
  <img src="https://img.shields.io/badge/Rust-GPUI-b3262e" alt="Built with Rust and GPUI">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-b3262e" alt="MIT license"></a>
</p>

<p align="center">
  <img src="docs/window.png" alt="The main window: fields and cover on the left, the files on the right">
</p>

<div align="center">

### Download

| | Bollino 0.4.0 |
| --- | --- |
| **Linux, AppImage** | [Bollino-0.4.0-x86_64.AppImage](https://github.com/echidistanti/bollino/releases/download/v0.4.0/Bollino-0.4.0-x86_64.AppImage) |
| **Windows, installer** | [Bollino-0.4.0-setup.exe](https://github.com/echidistanti/bollino/releases/download/v0.4.0/Bollino-0.4.0-setup.exe) |
| **Windows, portable** | [Bollino-0.4.0-windows-x64.7z](https://github.com/echidistanti/bollino/releases/download/v0.4.0/Bollino-0.4.0-windows-x64.7z) |
| **macOS, Apple Silicon** | [Bollino-0.4.0-macos-arm64.zip](https://github.com/echidistanti/bollino/releases/download/v0.4.0/Bollino-0.4.0-macos-arm64.zip) |

[All releases](https://github.com/echidistanti/bollino/releases) · [What each file does](#install) · [Requirements](#requirements)

</div>

> [!IMPORTANT]
> Bollino is not code signed, so the first start asks for a confirmation. On Windows press *More info → Run anyway*; on macOS [install it with three lines](#macos-from-the-terminal) and nothing is asked. It is published only here, on [GitHub Releases](https://github.com/echidistanti/bollino/releases).

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>14</h3>audio formats<br><sub>from MP3 and FLAC to DSF</sub></td>
    <td align="center" width="25%"><h3>100</h3>steps of undo<br><sub>names included, even after a restart</sub></td>
    <td align="center" width="25%"><h3>2</h3>online sources<br><sub>Deezer and MusicBrainz</sub></td>
    <td align="center" width="25%"><h3>0</h3>files renamed over another<br><sub>every write is checked first</sub></td>
  </tr>
</table>

## See it before it happens

Renaming, finding and replacing, numbering: every batch operation shows the names or the tags before and after, and waits for your yes.

<p align="center">
  <img src="docs/rename.png" width="80%" alt="Renaming files from their tags, with the names before and after">
</p>

## Why Bollino

- **One file or many.** Edits one file or many at once: the usual fields in a panel, all the others in *Extended tags*, and the cover, which takes pictures dropped or pasted on it.
- **Names and tags, both ways.** Renames files from their tags and fills tags from file names, with masks: `$num(%track%,2). %title%`.
- **Batch work.** Finds and replaces, changes case, numbers tracks. Every batch operation shows what it would do first.
- **Albums and covers online.** Finds albums and covers on [Deezer](https://www.deezer.com), or on [MusicBrainz](https://musicbrainz.org) and the [Cover Art Archive](https://coverartarchive.org): the settings say which.
- **Undo.** Undoes everything, names included, even after a restart: the last 100 steps.
- **English and Italian.** The window follows the light or dark look of the system, or stays as you choose in the settings.
- **Your colour.** Seven accents to choose from, in the settings.

## Supported formats

MP3, FLAC, MP4/M4A, AAC, Ogg Vorbis, Opus, Speex, WAV, AIFF, WavPack, Monkey's Audio, Musepack, DSF and DFF, through [Lofty](https://github.com/Serial-ATA/lofty-rs).

## How it treats your files

Tags are written into a copy beside the file. The copy is read back, and only then takes the place of the original. No file is ever renamed over another. An MP3 keeps the version of ID3v2 it has, and fields Bollino does not know stay where they are.

## Install

| System | File | How |
| --- | --- | --- |
| **Linux** | `Bollino-<version>-x86_64.AppImage` | One file: make it executable with `chmod +x` and open it. [Gear Lever](https://github.com/mijorus/gearlever) can add it to the menu and keep it up to date, with the `.zsync` file beside it on the release. |
| **Windows** | `Bollino-<version>-setup.exe` | Installer, for all users or just for you. |
| | `Bollino-<version>-windows-x64.7z` | Portable: a single `bollino.exe`. Windows 11 opens the archive by itself, Windows 10 needs [7-Zip](https://www.7-zip.org). |
| **macOS** | `Bollino-<version>-macos-arm64.zip` | `Bollino.app` for Apple Silicon (M1 and later). Unzip it and move it to *Applications*. The first start is refused: open *System Settings → Privacy & Security*, scroll to the line about Bollino and press *Open Anyway*, once for each version. |

### macOS, from the Terminal

A file downloaded with `curl` is not marked as coming from the internet, so macOS opens the app without the *Open Anyway* step. Paste this in the Terminal:

```sh
v=0.4.0
curl -fLO "https://github.com/echidistanti/bollino/releases/download/v$v/Bollino-$v-macos-arm64.zip"
ditto -x -k "Bollino-$v-macos-arm64.zip" /Applications
```

The same three lines with a newer version update it.

### Requirements

- *Linux:* 64 bit, as recent as Ubuntu 24.04, with Vulkan or OpenGL.
- *Windows:* 64 bit.
- *macOS:* 12 or later, Apple Silicon.

## Building from source

```sh
cargo build --release    # with a recent stable Rust
```

On Debian and Ubuntu, first:

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev
```

## Acknowledgements

Tags are read and written through [Lofty](https://github.com/Serial-ATA/lofty-rs). The music data comes from Deezer, MusicBrainz and the Cover Art Archive, which have terms of their own.

## Author & License

- **Author:** [echidistanti](https://github.com/echidistanti)
- **License:** [MIT](LICENSE)
