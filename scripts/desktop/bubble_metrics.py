"""Measure the visible Chinese glyphs in the disposable Checkout conversation.

The capture window is 1440 logical pixels wide. Only the expected area and
font size are fixed; both the bubble edge and ink bounds come from pixels.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image


SIZES = (13, 14, 15, 16, 17, 18, 20)
# Logical rectangles of the 2x proofs in the report.
CROPS = {f"bubble-{key}": (990, 160, 1425, 284) for key in (*SIZES, "dark", "hit", "cancel")}
CROPS["bubble-wrap"] = (990, 330, 1425, 630)


def measure(filename, size=15, y=176, row_count=1, right=1411, *, frame=(0, 0, 1440, 868)):
    with Image.open(filename) as image:
        x0, y0, x1, y1 = frame
        scale = image.width / (x1 - x0)
        assert scale in (1, 2) and image.height == (y1 - y0) * scale
        h = 16 + row_count * size * 1.6
        roi = (998 - x0, y - 4 - y0, right + 3 - x0, y + h + 4 - y0)
        pixels = np.array(
            image.crop(tuple(round(x * scale) for x in roi)).convert("L"), dtype=float
        )
    background = np.median(pixels[:int(2 * scale)])
    # Sample inside the top padding. This works with both light and dark palettes.
    fill = np.median(pixels[int(9 * scale), -int(70 * scale):-int(21 * scale)])
    delta = fill - background
    assert abs(delta) >= 7, f"{filename}: missing bubble at {y}"
    sign = np.sign(delta)
    rows, cols = np.where((pixels - background) * sign > abs(delta) / 2)
    x0, x1, y0, y1 = cols.min(), cols.max(), rows.min(), rows.max()
    glyphs = (pixels[y0:y1+1, x0:x1+1] - fill) * sign > 60
    ink, _ = np.where(glyphs)
    assert ink.size, f"{filename}: empty text"
    top = ink.min() / scale
    bottom = (y1 - y0 - ink.max()) / scale
    return dict(
        top=float(top), bottom=float(bottom), offset=float((top - bottom) / 2),
        rows=int(np.sum(np.diff(np.r_[0, glyphs.any(axis=1), 0]) == 1)),
        height=float((y1 - y0 + 1) / scale),
    )


def check(folder, renderer="native", ext="png", *, cropped=False):
    def sample(name, *params):
        scene = f"bubble-{name}"
        frame = CROPS[scene] if cropped else (0, 0, 1440, 868)
        return measure(folder / f"{renderer}-{scene}.{ext}", *params, frame=frame)

    stats = {str(n): sample(str(n), n) for n in SIZES}
    stats.update(dark=sample("dark"), hit=sample("hit", 15, 220), cancel=sample("cancel"))
    for label, y in [("auto", 348), ("return", 544)]:
        stats[label] = sample("wrap", 15, y, 2, 1401)
    for key, result in stats.items():
        expected_rows = 2 if key in ("auto", "return") else 1
        size = int(key) if key.isdigit() else 15
        assert abs(result["offset"]) <= 1, (key, result)
        assert abs(result["height"] - (16 + expected_rows * size * 1.6)) <= 0.5, (key, result)
        assert result["rows"] == expected_rows, (key, result)
    return stats


if __name__ == "__main__":
    print(json.dumps(check(Path(sys.argv[1])), indent=2))

