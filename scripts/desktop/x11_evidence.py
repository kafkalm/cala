"""Validate release test evidence without publishing profiles, command lines or paths."""
import json


def reference_build(root, mac):
    source = json.loads((root / "baseline.json").read_text())
    for key in ("commit", "desktopTree", "coreTree", "version"):
        if source[key] != mac[key]:
            raise ValueError(f"Linux reference differs from Mac for {key}")
    digests = {line.split()[-1].split("/")[-1]: line.split()[0]
               for line in (root / "binaries.sha256").read_text().splitlines()}
    for name, key in (("cala-core", "core"), ("index.html", "bundle"), ("electron", "runtime")):
        assert digests[name] == source[key], name
    return source


def viewport(root):
    size = json.loads((root / "viewport.json").read_text())
    assert (size["width"], size["height"], size["scale"]) == (1440, 868, 1)
    assert size["menu"] >= 0 and size["windowHeight"] == size["height"] + size["menu"]
    return size


def check_window(log, app, size):
    h = size["windowHeight"] if app == "Electron" else size["height"]
    assert any(s.startswith(f"window {size['width']} {h} ") for s in log), app


def race_end(folder, client):
    """Compare the list itself, excluding the lane clock and scrollbar."""
    import numpy as np
    from PIL import Image
    def crop(name):
        prefix = "linux-electron-" if client == "Electron" else "linux-"
        with Image.open(folder / (prefix + "race-" + name + ".png")) as im:
            return np.asarray(im.crop((283, 290, 604, 770)).convert("RGB"), np.int16)
    last = crop("last")
    def change(name):
        return round(100 * float((np.max(abs(last - crop(name)), axis=2) > 16).mean()), 3)
    delta, after = change("tick32"), change("check")
    assert delta > 2 and after < 0.1, (client, delta, after)
    top, tick, back = crop("roster"), crop("tick1"), crop("return")
    # Match the same fixed middle rows within each app. Repeated lines allow
    # local minima one row apart, so include names, badges and descriptions.
    def displacement(before, after):
        overlap = after[20:250, 5:300].astype(np.float32)
        return min(range(201), key=lambda dy: np.abs(
            overlap - before[20 + dy:250 + dy, 5:300]).mean())
    step = displacement(top, tick)
    outer = displacement(crop("tick32"), last)
    restored = round(100 * float((np.max(abs(top - back), axis=2) > 16).mean()), 3)
    assert abs(step - 120) <= 1 and restored < 0.1, (client, step, restored)
    return dict(toBottom=delta, after=after, first=step, reverse=restored, outer=outer)


def account_focus(root, hashes, size):
    """Distinguish the dialog and the list after keyboard activation.
    The direct Add and post-removal captures are same-client controls.
    """
    import numpy as np
    from PIL import Image
    box = (488, 296, 953, 577)
    trials = {}
    for client in ("Electron", "GPUI"):
        rows = []
        for key in ("accounts", "accounts-2", "accounts-3"):
            folder = root / f"{key}-{client}"
            assert (folder / "binaries.sha256").read_text().splitlines() == hashes
            log = (folder / "run.log").read_text().splitlines()
            assert log[-1] == "PASS", folder
            check_window(log, client, size)
            assert [s for s in log if s.startswith("PASS isolated accounts ")] == [
                "PASS isolated accounts 3", "PASS isolated accounts 2"
            ], folder

            def shot(name):
                prefix = "linux-electron-" if client == "Electron" else "linux-"
                with Image.open(folder / (prefix + "account-" + name + ".png")) as pic:
                    return np.array(pic.crop(box).convert("RGB"), np.int16)

            def difference(a, b):
                return round(100 * float((np.max(abs(a - b), axis=2) > 16).mean()), 2)

            add, removed, reenter = (shot(n) for n in ("add", "removed", "reenter"))
            assert difference(add, removed) > 10, folder
            dialog, listing = difference(add, reenter), difference(removed, reenter)
            result = "opened" if dialog < 2 else "list" if listing < 2 else "unknown"
            rows.append(dict(dialog=dialog, listing=listing, result=result))
        trials[client] = rows
    return dict(box=list(box), trials=trials)


def draft_position(folder, client):
    """Compare a direct paste with an explicit jump to the last line.

    Exclude the blinking caret and scrollbar. Keep the line numbers in the
    sample so a jump from 01..14 to 11..24 cannot go undetected.
    """
    import numpy as np
    from PIL import Image

    prefix = "linux-electron-" if client == "Electron" else "linux-"
    box = (492, 262, 683, 532)

    def shot(name):
        with Image.open(folder / (prefix + name + ".png")) as img:
            return np.array(img.crop(box).convert("RGB"), np.int16)

    def change(a, b):
        return round(float((np.max(abs(a - b), axis=2) > 16).mean()) * 100, 3)

    start, end, back = (shot(n) for n in ("topic-draft-start", "topic-draft-end", "draft-return"))
    results = dict(box=list(box), pasteToEnd=change(end, back), startToEnd=change(start, back))
    assert results["startToEnd"] > 1 and results["pasteToEnd"] < 0.5, (client, results)
    return results


def terminal_track(folder, client):
    """Locate the long scrollbar thumb between the two arrow controls."""
    from PIL import Image
    prefix = "linux-electron-" if client == "Electron" else "linux-"

    def begin(name):
        with Image.open(folder / (prefix + "term-" + name + ".png")) as img:
            line = img.convert("RGB").crop((733, 851, 1157, 852))
            points = [x for x in range(line.width) if max(line.getpixel((x, 0))) < 182]
            assert len(points) > 240, (client, name)
            return min(points) + 733

    xs = [begin(s) for s in ("deep", "start", "end")]
    assert xs[0] - xs[1] >= 100 and abs(xs[0] - xs[2]) <= 1, (client, xs)
    return xs


# Counts refer to distinct launches. A successful capture alone does not
# establish that a shortcut, terminal command or clipboard write worked.
CASES = {
    "selection": ("跨表格、代码块与列表复制", ("clipboard blocks", "clipboard table", "clipboard body")),
    "composition": ("100 次拼音选词、取消、撤销、重做和候选框定位", ("100 confirmed conversions",)),
    "ime": ("中文组词、取消、英文混输", ("composed message submitted once",)),
    "caret": ("光标静置与恢复", ("caret idle", "caret resume", "composed message submitted once")),
    "web": ("内嵌网页访问和打字", ("real Core port preview", "embedded page received keyboard input")),
    "memory": ("内嵌网页内存归属和关闭", ("real Core port preview", "browser and network helpers")),
    "terminal": ("终端命令、输出和长路径选中复制", ("terminal command and exact output", "clipboard path")),
    "hotkey": ("快捷键恢复窗口", ("window active",)),
    "pdf": ("PDF 翻页、缩放、关闭", ()),
    "chart": ("图表展开、换肤、收起", ()),
    "wide": ("宽图表展开", ()),
    "scale": ("125% 缩放后访问网页", ("real Core port preview",)),
    "theme": ("深浅色连续切换", ()),
    "drop": ("外部拖放、重启恢复、移除和取消", ("external drop, persisted 3", "external drop, persisted 8", "external drop, persisted 6", "restored after relaunch", "explicit cancellation cleared draft")),
    "picker": ("系统文件选择、取消、上次目录和附件", tuple("chooser " + key for key in ("cancel", "project", "child", "attachment"))),
    "focus": ("项目键盘导航、确认和焦点回归", ("reverse Tab, forward wrap, Return and prompt focus",)),
    "find": ("文件查找、前进、回退和清空", ("current result matches top", "current result next bottom",
                                               "current result back top", "current result cleared none")),
    "reader": ("源码跨行、换行符、键盘选择和全选", tuple(f"raw bytes {k} " for k in ("word", "keys", "wrap", "source"))),
    "patch": ("变更单行、多行、跨屏和全选", tuple(f"clipboard {k} " for k in ("line", "lines", "edge", "all"))),
    "approval": ("审批详情局部和完整复制", ("clipboard cwd ", "clipboard json ")),
    "xwayland": ("XWayland 内嵌网页访问和打字", ("real Core port preview", "embedded page received keyboard input")),
}


def rendered_checks(folder, name):
    """Verify display effects that a successful X11 click alone cannot prove.

    These use the private 1440x868 X11 run and known content from long.py.
    Run offline with the report dependencies, never on the user's display.
    """
    import numpy as np
    from PIL import Image

    scale = 2 if name == "webclip" else 1

    def scene(key):
        with Image.open(folder / f"linux-{key}.png") as screen:
            assert screen.size == (1440 * scale, 868 * scale), (key, screen.size)
            return np.asarray(screen.convert("RGB"), dtype=np.int16)

    def pixels(image, color):
        return np.abs(image - color).sum(axis=2) < 15

    if name in ("accounts", "provider", "connector"):
        def focus(key):
            # Both borders and the three rows of outer focus shadow must be visible.
            band = scene(key)[:, 660:903]
            y = np.flatnonzero((np.max(abs(band - (96, 116, 164)), axis=2) < 4).sum(axis=1) > 231)
            assert len(y) == 2 and y[1] - y[0] == 37, (key, y)
            top, bottom = y
            for ring in (band[top-3:top], band[bottom+1:bottom+4]):
                assert (np.max(abs(ring - (236, 238, 244)), axis=2) < 3).mean() > .98, key
            assert np.min(band[[top-4, bottom+4]]) > 250, key
            return top

        if name == "accounts":
            add, edit, changed = map(focus, ("account-add", "account-edit", "account-changed"))
            assert add < edit == changed
            closed = "account-saved"
        elif name == "provider":
            initial, top, bottom = map(focus, ("api-form", "api-name", "api-ready"))
            assert top + 54 == initial and bottom - top == 4 * 54
            closed = "api-saved"
        else:
            assert focus("connector-partial") - focus("connector-fields") == 54
            closed = "connector-closed"
        assert np.median(scene(closed)[555:585, 985:1165]) > 245, closed
        return ["38 px input with 3 px focus ring", "dialog closed"]

    if name in ("terminal-page", "terminal-clipboard", "topic-host"):
        def diff(a, b, threshold=20):
            return (np.max(abs(a-b), axis=2) > threshold).sum()
        if name == "terminal-page":
            a, b, c = (scene(k)[195:811, 733:884] for k in ("term-tail", "term-page-up", "term-page-down"))
            assert diff(a, b) > 700 and diff(a, c) < 100
            return ["page changed and returned to the same rendered terminal lines"]
        if name == "terminal-clipboard":
            a, b, c, d = (scene(k)[195:810, 733:840] for k in (
                "term-select-above", "term-below-selection", "term-select-below", "term-above-selection"))
            assert diff(a, b) > 700 and diff(c, d) > 700
            return ["selected lines moved outside the viewport in both directions"]
        a, b, c = (scene(k)[295:324, 492:945] for k in ("topic-local", "topic-remote", "topic-return"))
        assert diff(a, b, 24) > 120 and diff(a, c, 24) < 115
        return ["both destination fields returned to the original rendered labels"]
    if name == "terminal-extend":
        for key in ("term-anchor-171", "term-extend-down", "term-extend-up", "term-wide-first", "term-wide-second"):
            scene(key)
    if name == "resources":
        initial, memory, menu, grouped = (scene(k) for k in
            ("resources", "resource-memory", "resource-menu", "resource-types"))
        # The sort arrow moves from CPU to RAM. The amount of memory
        # and the number of running processes vary between samples.
        def changed(a, b):
            return np.max(np.abs(a - b), axis=2) > 30
        assert changed(initial, memory)[422:445, 249:398].sum() > 25
        assert changed(memory, menu)[687:762, 188:396].sum() > 450
        # Grouping by type fits the four rows without clipping. The header
        # moves down and the bottom four labels are spaced 34px apart.
        assert changed(menu, grouped)[440:555, 20:380].sum() > 1200
        ink = (grouped[610:754, 22:175].mean(axis=2) < 170).sum(axis=1) > 1
        y = np.flatnonzero(ink)
        centers = [np.mean(row) for row in np.split(y, np.flatnonzero(np.diff(y) > 1) + 1) if row.size > 3]
        assert len(centers) == 4 and max(abs(np.diff(centers)-34)) < 2, centers
        return ["sorted by memory", "group menu opened", "four process types"]
    if name in ("web", "xwayland", "webclip"):
        prefix = "xws-" if name == "xwayland" else ""
        for key in ("page", "web-input"):
            banner = pixels(scene(prefix + key), (36, 100, 170))
            assert banner.sum() > 20000 * scale * scale, key
            assert 50 * scale <= (banner.sum(axis=1) > 160 * scale).sum() <= 65 * scale, key
        assert pixels(scene(prefix + "web-closed"), (36, 100, 170)).sum() < 1000
        effects = ["preview header at the expected scale", "preview closed"]
        if name == "webclip":
            # In addition to the page's input event, check the field pixels
            # after paste, cut and paste back. A blinking caret is at most 60px.
            def ink(key):
                return (scene(key)[578:631, 1473:1857].max(axis=2) < 192).sum()
            assert ink("from-cala") > 2500 and ink("web-cut") < 120 and ink("web-loop") > 2500
            effects.append("filled, cleared and filled field at 2x")
        return effects
    if name == "memory":
        # Browser RSS is the orange segment of the stacked meter. Ignore
        # the dot in the legend, which is present even for an empty group.
        def browser_width(key):
            mask = pixels(scene(key)[470:598, 27:394], (228, 160, 77))
            return int(mask.sum(axis=1).max())
        assert min(browser_width(k) for k in ("monitor-web", "monitor-process")) > 20
        assert browser_width("monitor-closed") < 4
        return ["WebView memory shown in both group states", "browser share cleared on close"]
    if name in ("hotkey", "portal"):
        def logo(key):
            return np.sum(np.ptp(scene(key)[345:435, 572:688], axis=2) > 48)
        assert logo("board") < 50 and logo("bot-hotkey") > 300 and logo("bot-after") > 300
        if name == "portal":
            assert logo("portal-other") < 50 and logo("portal-revoked") < 50
            return ["foreign and revoked triggers ignored", "Bot visible after rebind and repeat"]
        return ["Bot logo appeared and remained visible after repeat"]
    if name == "theme":
        for key, dark in (("board", False), ("dark", True), ("reversed", True), ("light", False)):
            lum = np.median(scene(key))
            assert (lum < 55 if dark else lum > 220), (key, lum)
        return ["light to dark", "interrupted transition ends dark", "returned to light"]
    if name == "scale":
        # Header of the page served by the private HTTP server in linux-test.cjs.
        counts = [pixels(scene(key), (36, 100, 170)).sum()
                  for key in ("scale-session", "scale-page", "scale-back")]
        assert counts[0] < 200 and counts[1] > 20000 and counts[2] < 200, counts
        return ["scaled embedded page visible", "scaled child view closed"]
    if name == "pdf":
        widths = []
        for key in ("pdf-links", "pdf", "pdf-page2", "closed-pdf"):
            page = scene(key)
            toolbar = (page[230:284, 757:1142, 0] < 100).mean()
            if key in ("pdf-links", "closed-pdf"):
                assert toolbar < 0.12, (key, toolbar)
                continue
            assert toolbar > 0.80, (key, toolbar)
            # The test PDF contains only 'Checkout audit - Page 1' / '... 2'.
            # Inspect the ink of the last digit. 2 has a long horizontal foot.
            ink = page[310:365, 780:1030, 0] < 150
            x = np.where(ink)[1]
            widths.append(int(np.ptp(x)))
            digit = ink[:, x.max()-7:x.max()+1].sum(axis=1)
            foot = digit[digit > 0][-2:].max()
            assert (foot <= 3 if key == "pdf" else foot >= 6), (key, foot)
        assert widths[1] > widths[0] * 1.17, widths
        return ["PDF opened on page 1", "page 2 digit", "text enlarged", "PDF closed"]
    if name in ("chart", "wide"):
        # The body of the actual submitted HTML switches the same button
        # from blue to green on expansion. Its location also follows reflow.
        def expanded(key):
            y, _ = np.where(pixels(scene(key), (5, 123, 69)))
            assert len(y) > 1750, (key, len(y))
            return np.median(y)
        wide = name == "wide"
        initial = scene("viz-wide" if wide else "recovery-chart")
        assert pixels(initial, (16, 89, 161)).sum() > 1750
        assert pixels(initial, (5, 123, 69)).sum() < 50
        if wide:
            expanded("viz-wide-open")
            return ["wide chart changed to expanded state"]
        start = expanded("chart-open")
        assert np.median(initial) > 220 and np.median(scene("chart-dark")) < 55
        assert abs(expanded("chart-dark") - start) < 4
        moved = expanded("chart-move")
        assert moved - start > 80
        # Opening search and dismissing it in the gutter must leave the
        # chart intact whether the child stays live or uses a snapshot.
        original = scene("chart-move")
        for key in ("chart-search", "chart-back", "chart-dismiss"):
            assert abs(expanded(key) - moved) < 4, key
            diff = np.max(np.abs(scene(key) - original), axis=2) > 8
            menu = diff[50:195, 305:834].mean()
            assert (menu > .15 if key == "chart-search" else menu < .03), (key, menu)
            assert diff[202:710, 997:1380].mean() < .02, key
        checks = ["chart expansion", "expansion survived dark theme", "wheel moved chart",
                  "search preserved chart", "Escape closed search over chart",
                  "outside click dismissed search without toggling chart"]
        if (folder / "linux-chart-live.png").exists():
            live = scene("chart-live")
            assert pixels(live, (16, 89, 161)).sum() > 1750
            assert pixels(live, (5, 123, 69)).sum() < 50
            diff = np.max(np.abs(live - original), axis=2) > 8
            assert diff[50:195, 305:834].mean() > .15
            checks.append("uncovered chart received click while search stayed open")
        return checks
    return []


def interaction_checks(root, *, only=None):
    hashes = (root / "binaries.sha256").read_bytes()
    result = {}
    cases = CASES.copy()
    for key in ("web", "pdf", "chart", "wide"):
        title, required = CASES[key]
        cases["wayland/" + key] = ("纯 Wayland · " + title, required + ("native Wayland process without DISPLAY",))
    if (root / "wayland/composition").is_dir():
        title, required = CASES["composition"]
        cases["wayland/composition"] = ("纯 Wayland · " + title, required + ("native Wayland process without DISPLAY",))
    cases["wayland/portal"] = ("纯 Wayland · 快捷键协议（隔离 D-Bus，未授权系统热键）",
                                ("XDG bind CTRL+SHIFT+k", "native Wayland process without DISPLAY"))
    cases["wayland/webclip"] = ("纯 Wayland · 2 倍缩放、中英文跨组件复制与剪切",
                                ("real Core port preview", "native Wayland process without DISPLAY"))
    if only:
        ring = "38 px input with 3 px focus ring"
        cases.update({
            "resources": ("监视器内存排序与分组菜单", ()),
            "accounts": ("账号别名和排序", ("isolated accounts 3", "alias submitted once", ring)),
            "provider": ("API 校验和保存", ("provider not submitted", "custom provider saved", ring)),
            "connector": ("Slack 和飞书表单", ("local Slack and Feishu extensions installed", "connector still present", ring)),
            "terminal-page": ("终端键盘翻页", ("Shift+PageUp and Shift+PageDown moved 35 rows", "page changed and returned")),
            "terminal-alt": ("全屏终端滚轮", ("fullscreen PTY got exactly one up and one down arrow",)),
            "terminal-split": ("长按快捷键分栏和关闭", ("PTY half 36 24", "PTY single 36 53")),
            "terminal-modifiers": ("分栏后先松修饰键", ("PTY half 36 24", "PTY single 36 53")),
            "terminal-clipboard": ("跨屏双向复制", tuple(f"Ctrl+Shift+C copied selected offscreen row {n}" for n in (171, 207))),
            "topic-host": ("跨设备回切项目和提交键", tuple(f"Topic device, project and draft matched {s}" for s in ("local", "remote", "return"))
                           + ("Ctrl+Shift+Enter kept the draft", "Ctrl+Enter created exactly one Topic and one task on the opening local project")),
            "terminal-extend": ("Shift 跨页扩选与中文宽字符", tuple(f"Shift click copied exactly 35 hard lines starting at {n}" for n in (171, 172))
                                + tuple(f"Shift click on second cell copied exactly one wide character {n}" for n in ("first", "second"))),
            "quick-quit": ("草稿快速关闭与重启", ("exact draft saved and restored in composer after Ctrl+Q relaunch",
                            "exact draft saved and restored in composer after Ctrl+W reopen", "restored after relaunch")),
            "quick-editor": ("文件快速退出与重开", ("last saved edit displayed after relaunch", "restored after relaunch")),
        })
        cases = {key: cases[key] for key in only}
    for name, (title, required) in cases.items():
        folder = root / name
        # The Wayland-only cases do not launch Electron. Match both executables.
        expected = hashes.splitlines()[:2] if name.startswith("wayland/") else hashes.splitlines()
        assert (folder / "binaries.sha256").read_bytes().splitlines() == expected, name
        log = (folder / "run.log").read_text().splitlines()
        assert log[-1] == "PASS", name
        checks = [s[5:] for s in log if s.startswith("PASS ")]
        if name == "quick-editor":
            assert {"edit persisted before desktop process exit", "file contents matched the last edit at process exit"}.intersection(checks), name
        if name in ("terminal-split", "terminal-modifiers"):
            cycles = 2 if name == "terminal-split" else 1
            assert [s for s in checks if s.startswith("PTY ")] == [
                "PTY single 36 53", *(["PTY half 36 24", "PTY single 36 53"] * cycles)]
        for item in rendered_checks(folder, folder.name):
            if not any(s.startswith(item) for s in checks):
                checks.append(item)
        for key in required:
            assert any(s.startswith(key) for s in checks), (name, key)
        if name == "wayland/webclip":
            stem = "embedded page received keyboard input "
            text = "Hello帮我检查这次提交的改动Cala"
            assert [s.removeprefix(stem) for s in checks if s.startswith(stem)] == [
                "Hello", text, "(empty)", text + "Next"]
        scenes = [s.split()[1] for s in log if s.startswith("scene ")]
        assert scenes and all((folder / f"linux-{s}.png").is_file() for s in scenes), name
        result[name] = dict(title=title, checks=checks, scenes=scenes)
        if folder.name == "composition":
            result[name]["positions"] = json.loads((folder / "ime-positions.json").read_text())
    return result
