"""Bundle the two offline reports and the exact images in their scene list."""
import json
import zipfile
from hashlib import sha256
from html.parser import HTMLParser
from pathlib import Path

from screen_metrics import BLOCKED


class Images(HTMLParser):
    def __init__(self):
        super().__init__()
        self.files = set()

    def handle_starttag(self, tag, attrs):
        if tag == "img":
            self.files.add(dict(attrs)["src"])


def package(source, destination):
    data = json.loads((source / "ui-data.json").read_text())
    images = Images()
    images.feed((source / "index.html").read_text())
    files = {"index.html", "compare.html", "ui-data.json", "performance-data.json", "source-lines.csv"}
    if (source / "transition.html").is_file():
        files.update({"transition.html", "transition-data.json"})
    files.update(images.files)
    files.update("screens/" + name for name in data.get("retina", {}))
    for scene in data["scenes"] + data.get("linux", {}).get("scenes", []):
        name = scene["name"]
        assert name.removeprefix("linux-") not in BLOCKED
        for item in ([scene, scene["control"]] if "control" in scene else [scene]):
            files.update(f"screens/{client}-{item['name']}.webp" for client in ["native", "electron"])

    # Raw captures, the temporary Core directory and unreferenced previews
    # never enter this archive. Prefer compression only for structured data.
    destination.parent.mkdir(exist_ok=True, parents=True)
    scratch = destination.with_suffix(".tmp")
    with zipfile.ZipFile(scratch, "w") as archive:
        for name in sorted(files):
            file = source / name
            assert file.resolve().is_relative_to(source.resolve()) and file.is_file()
            method = zipfile.ZIP_STORED if file.suffix in (".webp", ".png") else zipfile.ZIP_DEFLATED
            archive.write(file, name, method)
    with zipfile.ZipFile(scratch) as archive:
        assert set(archive.namelist()) == files
        assert archive.testzip() is None
    scratch.replace(destination)
    print(len(files), "files", sha256(destination.read_bytes()).hexdigest(), destination.name)


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    package(root / "docs/desktop-gpui", root / ".cala/delivery/Cala-GPUI-reports.zip")

