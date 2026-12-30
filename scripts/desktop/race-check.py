"""Check real rendered roster positions, the preview letter and keyboard ring."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image


def check(name, expanded=False, preview=None):
    with Image.open(Path(sys.argv[1]) / f"native-race-{name}.png") as image:
        scale = image.width / 1440
        # Work in logical points, preserving line widths on Retina.
        def colors(x, y, right, bottom):
            box = tuple(round(v * scale) for v in (x, y, right, bottom))
            return np.array(image.crop(box).convert("RGB"), dtype=int).transpose(2, 0, 1)

        def status(x, y):
            r, g, b = colors(x-8, y-8, x+8, y+8)
            return np.sum((g-r > 38) & (g-b > 17)) / scale**2 > 17

        if expanded:
            assert all(status(336, y) for y in (314, 413, 512)), name
            assert not status(450, 360), name
        else:
            assert all(status(x, y) for x in (317, 383, 450, 516, 583)
                       for y in (316, 360, 404, 448)), name
        if preview:
            # Below the cap stroke, B has two stems. T has a single central one.
            r, _, _ = colors(328, 492, 338, 497)
            span = np.flatnonzero((r < 170).any(axis=0))
            assert len(span) and (np.ptp(span) / scale > 4) == (preview == "B"), name
            if preview == "B":
                r, _, b = colors(370, 293, 412, 298)
                assert np.sum(b-r > 45) / scale**2 > 30, name
            else:
                r, _, _ = colors(565, 440, 572, 454)
                assert np.median(r) > 250, name
    print("PASS roster", name, preview or ("expanded" if expanded else "collapsed"))


if sys.argv[2] == "reverse":
    for state in ("reopened", "reduced-open"):
        check(state, expanded=True)
    for state in ("reversed", "reduced-closed"):
        check(state)
    check("hover-last", preview="T")
else:
    check("focus-second", preview="B")

