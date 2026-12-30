"""Rescore the main-sync report or a selection of freshly captured full windows."""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np

from screen_metrics import RENDERERS, measure, read_rgb


report = Path(__file__).resolve().parents[2] / "docs/desktop-gpui/main-sync"
scenes = {s["name"]: s for s in json.loads((report / "ui.json").read_text())}
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("scenes", nargs="*", metavar="NAME")
parser.add_argument("--raw", type=Path, help="CALA_TEST_OUTPUT with Electron PNGs and native/GPUI PNGs")
args = parser.parse_args()
unknown = set(args.scenes) - scenes.keys()
if unknown:
    parser.error(f"unknown scenes: {sorted(unknown)}")

failed = []
selected = args.scenes or list(scenes)
for name in selected:
    scene = scenes[name]
    images = []
    for app in RENDERERS:
        if args.raw:
            source = args.raw
            if app == "native" and name != "long":
                source = source / "native"
            image = read_rgb(source / f"{app}-{name}.png", scale=2, size=tuple(scene["size"]))
        else:
            path = report / "screens" / f"{app}-{name}.webp"
            image = read_rgb(path, scale=1, size=tuple(scene["size"]))
            if hashlib.sha256(image.astype(np.uint8)).hexdigest() != scene["sha256_rgb"][app]:
                raise ValueError(f"image hash mismatch: {path}")
        images.append(image)
    score = measure(*images)
    if not args.raw and any(scene[k] != value for k, value in score.items()):
        raise ValueError(f"metric mismatch: {name}")
    print(f'{name:<25} edge {score["edge"]:6.2f}  changed {score["changed"]:5.2f}%')
    if not score["pass"]:
        failed.append(name)
if failed:
    raise SystemExit(f"failed: {', '.join(failed)}")
print(f"{len(selected)}/{len(selected)} passed")
