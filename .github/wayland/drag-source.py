"""A small window to drag a song and a folder of songs from, offered the way a file manager does (text/uri-list)."""
import os
import pathlib
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

root = pathlib.Path("/tmp/drop")
album = root / "Città & Co"
files = [root / "Largo.mp3", album]
song = pathlib.Path(__file__).parents[2] / "tests/data/s.mp3"
for f in (files[0], album / "01 Allegro.mp3", album / "02 Adagio.mp3"):
    f.parent.mkdir(parents=True, exist_ok=True)
    if not f.exists():
        f.write_bytes(song.read_bytes())
if os.environ.get("DRAG"):
    files = [pathlib.Path(os.environ["DRAG"])]
GLib.set_prgname("drag-source")
w = Gtk.Window(title="Source")
box = Gtk.EventBox()
box.add(Gtk.Label(label="a song and a folder"))
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
box.drag_source_add_uri_targets()
box.connect("drag-begin", lambda *_: print("begin", flush=True))
box.connect("drag-end", lambda *_: print("end", flush=True))
box.connect("drag-data-get", lambda _w, _c, data, *_: (print("asked", flush=True), data.set_uris([f.as_uri() for f in files])))
w.add(box)
w.show_all()
Gtk.main()
