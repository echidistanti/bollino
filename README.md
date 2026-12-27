<img src="assets/icon-128.png" alt="" width="96">

# Bollino

An audio tag editor for Linux, in the spirit of [Mp3tag](https://www.mp3tag.de/en/). Written in Rust with GPUI. macOS and Windows will follow.

*Bollino* is Italian for sticker: the one in the middle of a record.

![The main window: fields and cover on the left, the files on the right](docs/window.png)

## Install

Download the AppImage from the [latest release](https://github.com/echidistanti/bollino/releases/latest), make it executable and open it:

```sh
chmod +x Bollino-*-x86_64.AppImage
./Bollino-*-x86_64.AppImage
```

It needs a 64-bit Linux as recent as Ubuntu 24.04 and a graphics driver with Vulkan or OpenGL. On Ubuntu 22.04 it starts, but in our tests its window stayed empty. [Gear Lever](https://github.com/mijorus/gearlever) can add it to the menu and keep it up to date.

The window speaks English and Italian, and follows the light or dark look of the system.

## What it does

- Edits one file or many at once: the usual fields in a panel, all the others in *Extended tags*, and the cover, which takes pictures dropped or pasted on it.
- Renames files from their tags and fills tags from file names, with the masks of Mp3tag: `$num(%track%,2). %title%`.
- Finds and replaces, changes case, numbers tracks. Every batch operation shows what it would do first.
- Finds albums on [MusicBrainz](https://musicbrainz.org) and covers on the [Cover Art Archive](https://coverartarchive.org).
- Undoes everything, names included, even after a restart: the last 100 steps.

MP3, FLAC, MP4/M4A, AAC, Ogg Vorbis, Opus, Speex, WAV, AIFF, WavPack, Monkey's Audio, Musepack, DSF and DFF, through [Lofty](https://github.com/Serial-ATA/lofty-rs).

![Renaming files from their tags, with the names before and after](docs/rename.png)

## How it treats your files

Tags are written into a copy beside the file. The copy is read back, and only then takes the place of the original. No file is ever renamed over another. An MP3 keeps the version of ID3v2 it has, and fields Bollino does not know stay where they are.

## Building

`cargo build --release`, with a recent stable Rust. On Debian and Ubuntu:
`sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev`.

## License

MIT. The music data comes from MusicBrainz and the Cover Art Archive, which have terms of their own.
