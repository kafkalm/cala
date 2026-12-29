"""Compare only the requested local GPUI captures. Never modify the reference report."""
import argparse
import hashlib
import json
import os
from pathlib import Path

import numpy as np
from screen_metrics import BLOCKED, read_rgb, score_images

REPORT = Path(__file__).resolve().parents[2] / "docs/desktop-gpui"


def compare(directory, cases):
    reference = json.loads((REPORT / "ui-data.json").read_text())
    scenes = {scene["name"]: scene for scene in reference["scenes"]}
    runs = json.loads((directory / "checks.json").read_text())["tests"]
    # If two flows write the same file, only the last writer owns that image.
    owner = {name: key for key in sorted(runs, key=lambda k: runs[k]["started"])
             for name in runs[key]["screens"]}
    out = dict(reference=reference["source"]["commit"], cases={}, scenes=[], skipped=[])
    for case in dict.fromkeys(cases):
        run = runs.get(case)
        if not run or not run["ok"] or run.get("mode") != "native":
            raise ValueError(f"Run a passing GPUI case first: {case}")
        out["cases"][case] = dict(profile=run["profile"], capture=run["capture"],
                                  coreMatches=run["core"] == reference["source"]["core"])
        for name in dict.fromkeys(run["screens"]):
            if name in BLOCKED or name not in scenes:
                out["skipped"].append(name)
                continue
            if owner[name] != case:
                raise ValueError(f"{name} was replaced by {owner[name]}. Repeat {case}.")
            scene = scenes[name]
            size = scene["size"]
            expected = read_rgb(REPORT / "screens" / f"electron-{name}.webp", scale=1, size=size)
            if hashlib.sha256(expected.astype(np.uint8)).hexdigest() != scene["sha256_rgb"]["electron"]:
                raise ValueError(f"Reference pixel hash mismatch: {name}")
            actual = read_rgb(directory / f"native-{name}.png", scale=2, size=size)
            score = score_images(name, (expected, actual), size, scene["box"])
            out["scenes"].append(dict(case=case, name=name, **score))
    if not out["scenes"]:
        raise ValueError("No matching screenshots. Interaction-only cases have no visual score.")
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", nargs="+")
    folder = Path(os.getenv("CALA_TEST_OUTPUT") or ".cala/qa") / "native"
    try:
        result = compare(folder, parser.parse_args().case)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    output = folder / "comparison.json"
    output.write_text(json.dumps(result, indent=2) + "\n")
    if not all(c["coreMatches"] for c in result["cases"].values()):
        print("Core differs from the reference. Use these scores only for local diagnosis.")
    rows = result["scenes"]
    failures = [row["name"] for row in rows if not (row["pass"] and row["whole"]["pass"])]
    print(f'{len(rows)-len(failures)}/{len(rows)} passed · {len(result["skipped"])} unpaired · {output}')
    if failures:
        print("Check:", ", ".join(failures))
        raise SystemExit(1)


if __name__ == "__main__":
    main()
