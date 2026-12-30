"""A temporary GTK drag source for the private X11 integration display."""
import os
import subprocess
import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

assert os.environ["CALA_X11_TEST_DISPLAY"] == os.environ["DISPLAY"]
target_x, target_y = map(int, sys.argv[1:3])
uris = [Path(name).as_uri() for name in sys.argv[3:]]
source = Gtk.Window(type=Gtk.WindowType.POPUP)
source.set_default_size(72, 72)
source.move(0, 0)
box = Gtk.EventBox()
source.add(box)
box.add(Gtk.Label(label="Files"))
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK,
                    [Gtk.TargetEntry.new("text/uri-list", 0, 0)], Gdk.DragAction.COPY)
box.connect("drag-data-get", lambda _w, _c, data, _i, _t: data.set_uris(uris))
source.show_all()


def pointer(*args):
    subprocess.run(["xdotool", *map(str, args)], check=True)


def move():
    global step
    step += 1
    if step == 0:
        pointer("mousemove", 15, 15, "mousedown", 1)
    elif step <= 14:
        pointer("mousemove", 15 + (target_x - 15) * step // 14, 15 + (target_y - 15) * step // 14)
    elif step == 18:
        pointer("mouseup", 1)
    elif step == 26:
        Gtk.main_quit()
        return False
    return True


step = -1
GLib.timeout_add(60, move)
try:
    Gtk.main()
finally:
    pointer("mouseup", 1)
    source.destroy()
