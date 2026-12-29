"""Drive a real fcitx5 Pinyin on the isolated X display or nested Wayland compositor and inspect both windows."""
from pathlib import Path
from PIL import ImageGrab
import gi
import json
import os
import subprocess
import sys
import time

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

x, y, count = map(int, sys.argv[1:4])
assert os.environ["DISPLAY"] == os.environ["CALA_X11_TEST_DISPLAY"]
out = Path(os.environ["CALA_TEST_OUTPUT"])
wayland = os.environ.get("CALA_TEST_PURE_WAYLAND") == "1"
if not wayland:
    clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
rect = x + 480, y + 620, x + 1210, y + 868


def key(*keys):
    subprocess.run(["xdotool", "key", "--delay", "36", *keys], check=True)


def type_text(text):
    subprocess.run(["xdotool", "type", "--delay", "14", text], check=True)


def verify(expected):
    key("ctrl+a", "ctrl+c")
    time.sleep(.08)
    text = (subprocess.check_output(["wl-paste", "--no-newline"], text=True, timeout=3)
            if wayland else clipboard.wait_for_text())
    assert text == expected, (i, text, expected)


def position():
    # fcitx5 classic UI draws a 2 px gray frame and highlights the first candidate.
    # XIM draws a caret. Wayland underlines the preedit range at its insertion point.
    for _ in range(24):
        time.sleep(.055)
        im = ImageGrab.grab(bbox=rect).convert("RGB")
        frame = im.load()
        for row in range(38, im.height - (31 if wayland else 52)):
            if frame[260, row] != (192, 192, 192) and frame[110, row] != (192, 192, 192):
                continue
            left = next((j for j in range(270) if frame[j, row] == (192, 192, 192)), None)
            if left is None or frame[left+7, row+(3 if wayland else 32)] != (128, 128, 128):
                continue
            if not all(frame[left+j, row] == (192, 192, 192) for j in range(100)):
                continue
            if wayland:
                for k in range(row-10, row):
                    start = next((c for c in range(im.width-40)
                                  if max(frame[c, k]) < 64 and
                                  all(max(frame[c+j, k]) < 64 for j in range(1, 40))), None)
                    if start is not None and abs(start-left) <= 2:
                        if i == 1:
                            im.save(out / "ime-preedit.png")
                        return {"index": i, "preedit": [480+start, 620+k],
                                "candidate": [480+left, 620+row]}
                continue
            for col in range(left-3, left+4):
                ink = [k for k in range(row-36, row-6) if max(frame[col, k]) < 32]
                if 15 <= len(ink) <= 23 and ink[-1]-ink[0]+1 == len(ink):
                    return {"index": i, "caret": [480+col, 620+ink[-1]],
                            "candidate": [480+left, 620+row]}
    im.save(out / "position-error.png")
    raise AssertionError(f"No candidate anchored to caret at round {i}")


rows = []
for i in range(1, count + 1):
    # A different line and column each time also prevents stale clipboard matches.
    prefix = "q" + str(i)
    suffix = "a" * (i % 17 + 1)
    before = prefix + "\n" + suffix
    spelling, word = ("zhongwen", "中文") if i % 2 else ("shuru", "输入")
    type_text(prefix)
    key("shift+Return")
    type_text(suffix)
    if i % 3:
        expected = before + word
    else:
        key("Up", "End")
        expected = prefix + word + "\n" + suffix
    key("ctrl+space")
    type_text(spelling)
    rows.append(position())
    key("space")
    key("ctrl+space", "ctrl+z")
    verify(before)
    key("Right", "ctrl+shift+z")
    verify(expected)
    key("Right", "ctrl+space")
    type_text("ceshi")
    key("Escape", "ctrl+space")
    verify(expected)
    if i != count:
        key("BackSpace")
    else:
        key("Right")
    if not i % 10:
        print("confirmed", i, file=sys.stderr, flush=True)
(out / "ime-positions.json").write_text(json.dumps(rows))
print(expected, end="")

