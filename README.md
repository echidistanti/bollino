<img src="assets/icon-128.png" alt="" width="96">

# Bollino

An audio tag editor for Linux, Windows and macOS, in the spirit of [Mp3tag](https://www.mp3tag.de/en/). Written in Rust with GPUI.

*Bollino* is Italian for sticker: the one in the middle of a record.

![The main window: fields and cover on the left, the files on the right](docs/window.png)

## Install

Download from the **[latest release](https://github.com/echidistanti/bollino/releases/latest)**:

| System | File | How |
| --- | --- | --- |
| **Linux** | `Bollino-<version>-x86_64.AppImage` | One file: make it executable with `chmod +x` and open it. [Gear Lever](https://github.com/mijorus/gearlever) can add it to the menu and keep it up to date, with the `.zsync` file beside it on the release. |
| **Windows** | `Bollino-<version>-setup.exe` | Installer, for all users or just for you. |
| | `Bollino-<version>-windows-x64.zip` | Portable: a single `bollino.exe`. |
| **macOS** | `Bollino-<version>-macos-arm64.zip` | `Bollino.app` for Apple Silicon (M1 and later). Unzip it and move it to *Applications*. The first start is refused: open *System Settings → Privacy & Security*, scroll to the line about Bollino and press *Open Anyway*, once for each version. |

**macOS without the *Open Anyway* step.** A file downloaded with `curl` in Terminal is not marked as coming from the internet, so macOS opens the app without asking. Put the version you want in `v` (it is in the release title) and run:

```sh
v=0.3.0
curl -LO "https://github.com/echidistanti/bollino/releases/download/v$v/Bollino-$v-macos-arm64.zip"
ditto -x -k "Bollino-$v-macos-arm64.zip" /Applications
```

The same three lines with a newer version update it.

Bollino is not code signed, so Windows SmartScreen may ask as well: *More info → Run anyway*. If macOS says the app is damaged, the zip was unpacked by something that dropped its signature: unpack it with the Finder, or run `xattr -dr com.apple.quarantine /Applications/Bollino.app`.

**What it needs**

- *Linux:* 64 bit, as recent as Ubuntu 24.04, with Vulkan or OpenGL. On Ubuntu 22.04 it starts, but in our tests its window stayed empty.
- *Windows:* 64 bit. Tried on the Windows Server of GitHub, not yet on a PC.
- *macOS:* 12 or later, Apple Silicon. Tried on the Macs of GitHub only.

The window speaks English and Italian, and follows the light or dark look of the system.

## What it does

- Edits one file or many at once: the usual fields in a panel, all the others in *Extended tags*, and the cover, which takes pictures dropped or pasted on it.
- Renames files from their tags and fills tags from file names, with the masks of Mp3tag: `$num(%track%,2). %title%`.
- Finds and replaces, changes case, numbers tracks. Every batch operation shows what it would do first.
- Finds albums and covers on [Deezer](https://www.deezer.com), or on [MusicBrainz](https://musicbrainz.org) and the [Cover Art Archive](https://coverartarchive.org): the settings say which.
- Undoes everything, names included, even after a restart: the last 100 steps.

MP3, FLAC, MP4/M4A, AAC, Ogg Vorbis, Opus, Speex, WAV, AIFF, WavPack, Monkey's Audio, Musepack, DSF and DFF, through [Lofty](https://github.com/Serial-ATA/lofty-rs).

![Renaming files from their tags, with the names before and after](docs/rename.png)

## How it treats your files

Tags are written into a copy beside the file. The copy is read back, and only then takes the place of the original. No file is ever renamed over another. An MP3 keeps the version of ID3v2 it has, and fields Bollino does not know stay where they are.

## Building

`cargo build --release`, with a recent stable Rust. On Debian and Ubuntu:
`sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev`.

## License

MIT. The music data comes from Deezer, MusicBrainz and the Cover Art Archive, which have terms of their own.
