"""Measure both CSS-sized frames. Never register, shift or mask the pictures."""
import hashlib
import json
from io import BytesIO
from pathlib import Path
import re

import numpy as np
from PIL import Image, ImageCms

from ui_scenes import FULL, SCENES, WINDOWS

# Some scenes are intentionally several snapshots of a shared pane. The app
# behind the overlay is included in whole-window numbers only.
BLOCKED = {
    "device-pair": "配对凭据不进入截图包",
    "pair-link": "配对凭据不进入截图包",
}
RENDERERS = ("electron", "native")


def srgb(image):
    # Playwright preserves the compositor's monitor profile. The Metal
    # readback is untagged sRGB. Match the two before averaging device pixels.
    profile = image.info.get("icc_profile")
    image = image.convert("RGB")
    if not profile:
        return image
    source = ImageCms.ImageCmsProfile(BytesIO(profile))
    return ImageCms.profileToProfile(image, source, ImageCms.createProfile("sRGB"))


def read_rgb(filename, *, scale=None, size=FULL[2:]):
    with Image.open(filename) as image:
        width, height = image.size
        if scale is None:
            scale = width // size[0]
        if scale not in (1, 2) or image.size != (size[0]*scale, size[1]*scale):
            raise ValueError(f'{filename}: expected {size} at {scale}x, got {image.size}')
        rgb = np.asarray(srgb(image), dtype=np.int16)
    if scale == 2:
        # Average each physical 2x2 square, ties to even. Sum in signed
        # int16 because PIL's reduce(2) rounds half steps differently.
        sums = rgb[::2, ::2] + rgb[1::2, ::2] + rgb[::2, 1::2] + rgb[1::2, 1::2]
        rgb = (sums + 1 + ((sums >> 2) & 1)) >> 2
    return rgb


def edges(im):
    return np.maximum(
        np.abs(im[1:, 1:] - im[1:, :-1]).max(axis=2),
        np.abs(im[1:, 1:] - im[:-1, 1:]).max(axis=2),
    ) >= 28


def cover(a, b):
    # Dilation is separable. Each edge point only counts once.
    padded = np.pad(b, ((0, 0), (2, 2)))
    cols = np.zeros_like(b)
    for i in range(5):
        cols |= padded[:, i:i+b.shape[1]]
    padded = np.pad(cols, ((2, 2), (0, 0)))
    neighborhood = np.zeros_like(b)
    for i in range(5):
        neighborhood |= padded[i:i+b.shape[0], :]
    return np.count_nonzero(a & neighborhood) / max(1, np.count_nonzero(a))


def measure(a, b):
    delta = np.abs(a - b)
    ea, eb = edges(a), edges(b)
    p, r = cover(ea, eb), cover(eb, ea)
    edge = float(200 * p * r / max(1e-9, p + r))
    changed = float((delta.max(axis=2) > 16).mean() * 100)
    return {
        "mae": round(float(delta.mean()), 2),
        "changed": round(changed, 2),
        "edge": round(edge, 2),
        "pass": edge >= 90 and changed <= 5,
    }


def screen_names(folder, renderer):
    return {p.stem[len(renderer) + 1:] for p in folder.glob(renderer + "-*.png")
            if re.fullmatch("[a-zA-Z0-9_-]+", p.stem)}


def check_syntax(name, images):
    """Prove that keyword, function, literal and string colors survive edits.
    Only inspect the text in accounting.rs, excluding the gutter and chrome.
    The last screenshot has a full selection, white on blue under Linux.
    """
    key = name.removeprefix("linux-")
    if not key.startswith("syntax-"):
        return
    for app, image in zip(RENDERERS, images):
        r, g, b = np.moveaxis(image[242:561, 765:1110], -1, 0)
        if key == "syntax-return":
            blue = (b > r + 25) & (g > r + 16) & (b > g + 10)
            assert np.count_nonzero(blue) > 20000, (name, app, "selection")
            continue
        colors = {
            "keyword": (b > r + 24) & (b > g + 34) & (r > g + 16),
            "function": (b > r + 25) & (g > r + 16) & (b > g + 10),
            "literal": (r > g + 36) & (g > b + 23),
            "string": (g > r + 22) & (g > b + 9),
        }
        for token, mask in colors.items():
            assert np.count_nonzero(mask) >= 50, (name, app, token)


def score_images(name, images, size, region):
    check_syntax(name, images)
    x0, y0, x1, y1 = region
    whole = measure(*images)
    local = whole if tuple(region) == (0, 0, *size) else measure(*(im[y0:y1, x0:x1] for im in images))
    return dict(whole=whole, **local)


def report_scene(name, folder, assets=None, *, linux_paths=None, control=None):
    group, caption, region = SCENES[name]
    size = WINDOWS.get(name, FULL[2:])
    if linux_paths:
        group = "Linux 桌面"
        name = "linux-" + name
    paths = linux_paths or [folder / f"{app}-{name}.png" for app in RENDERERS]
    if control:
        app, directory = control
        paths[RENDERERS.index(app)] = directory / f"{app}-{name}.png"
        name = "control-" + name
    images = [read_rgb(p, scale=1 if linux_paths else 2, size=size) for p in paths]
    meta = dict(name=name, group=group, caption=caption, box=region, size=size,
                **score_images(name, images, size, region))
    if assets is not None:
        digests = {}
        for app, rgb in zip(RENDERERS, images):
            pixels = rgb.astype(np.uint8)
            digest = hashlib.sha256(pixels).hexdigest()
            digests[app] = digest
            dest = assets / f"{app}-{name}.webp"
            image = Image.fromarray(pixels)
            # Lossless copies permit an independent recheck of every RGB score.
            image.save(dest, lossless=True, method=3)
            with Image.open(dest) as check:
                assert hashlib.sha256(check.convert("RGB").tobytes()).hexdigest() == digest, dest
        meta["sha256_rgb"] = digests
    return meta


def completed(folder):
    """Use only successful, timestamped runs in this acceptance directory."""
    runs = json.loads((folder / "checks.json").read_text())["tests"]
    refs = json.loads((folder / "references.json").read_text())
    def last_success(records):
        # Several tests can visit a common screen. An image overwritten by
        # a failing attempt must not inherit an earlier successful status.
        states = {}
        for record in sorted(records.values(), key=lambda r: r["started"]):
            for name in record["screens"]:
                states[name] = record["ok"]
        return {name for name, ok in states.items() if ok}

    passed = last_success(runs)
    comparison = last_success(refs)
    if runs.get("board", {}).get("ok"):
        comparison.update(("board-progress", "board-progress-dark"))
    # 'long' is captured during the paired performance run.
    if (folder / "performance.json").exists():
        data = json.loads((folder / "performance.json").read_text())
        if all(any(r["client"] == app and r["phase"] == "closed"
                   for r in data) for app in ("GPUI", "Electron")):
            comparison.add("long")
            passed.add("long")
    return comparison, passed

