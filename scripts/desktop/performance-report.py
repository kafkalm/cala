"""Summarize release runs, retaining the readings behind each reported number."""
from pathlib import Path
from statistics import median
from math import ceil
import argparse
import json
import xml.etree.ElementTree as ET
from x11_evidence import reference_build, check_window, viewport

ROOT = Path(__file__).resolve().parents[2]
MIB = 1024 ** 2
CLIENTS = ("Electron", "GPUI")
PHASES = {
    "chat": ("120 轮会话", [
        ("board", "看板"), ("session", "打开长会话"),
        ("scroll", "往返滚动"), ("closed", "退出会话 3 秒")]),
    "board": ("20 个项目与 1,000 个 Topic", [
        ("board", "全部项目"), ("search", "按完整标题搜索"), ("project", "定位到所属项目")]),
    "preferences": ("浏览两组偏好设置", [
        ("board", "初始看板"), ("settings", "通用设置"), ("dock", "展开 Dock 图标菜单"),
        ("flags", "展开语言菜单"), ("back", "回看板 2.4 秒")]),
    "photos": ("8 张 3000 × 2000 PNG 图片", [
        ("board", "项目看板"), ("inline", "8 张行内图"), ("detail", "原图放大 200%"),
        ("returned", "退出预览"), ("closed", "返回看板")]),
    "tabs": ("内嵌网页", [
        ("session", "会话"), ("Checkout", "第一个网页"), ("Review", "两个网页"),
        ("return", "切回第一个"), ("one", "关闭一个"), ("closed", "关闭全部"),
        ("idle", "再静置约 7 秒")]),
    "tray": ("新建话题，8 份本地 HTML", [
        ("form", "打开空白表单"), ("loading", "生成缩略图期间最高采样"),
        ("ready", "8 份附件放入后 9 秒"),
        ("closed", "关闭表单后 3 秒"), ("idle", "再静置约 7 秒")]),
    "markdown": ("2,400 段中文 Markdown 文件", [
        ("tree", "文件树"), ("read", "打开预览"), ("wheel", "向下滚动 18 次"),
        ("last", "查找并显示末段"), ("hidden", "关闭查找框"), ("closed", "关闭文件 3.1 秒")]),
    "source": ("2 万行 Rust 文件", [
        ("tree", "文件树"), ("read", "源码着色"), ("bottom", "滚到最后一行"),
        ("edit", "切到编辑"), ("closed", "关闭文件 3.1 秒")]),
    "terminal": ("终端", [
        ("shell", "打开终端"), ("history", "输出 1 万行"), ("images", "20 张 Kitty 图"),
        ("cleared", "清屏"), ("closed", "关闭终端")]),
}
FILES = {
    "capacity": "capacity.json", "history": "history.json", "paging": "paging.json",
    "board": "performance.json", "scrollbar": "scrollbar.json",
    "chat": "performance.json", "preferences": "performance.json",
    "photos": "photo-memory-release.json",
    "tray": "browser-memory-release.json", "source": "performance.json", "markdown": "performance.json",
    "tabs": "browser-memory-release.json", "terminal": "terminal-memory-release.json",
    "work": "work.json", "pace": "interaction.json", "stream": "stream.json",
    "baseline": "stream.json", "logs": "retention.json",
    "electron-logs": "retention-electron.json", "unique": "retention.json",
    "electron-unique": "retention-electron.json", "reopen": "photo-memory-release.json",
}


def hashes(folder):
    return {Path(p).name: h for h, p in
            (line.split(maxsplit=1) for line in (folder / "binaries.sha256").read_text().splitlines())}


def read(root, files=FILES):
    info = (root / "host.txt").read_text()
    result = {"host": info.splitlines(), "sha256": hashes(root), "measurements": {}}
    result["source"] = json.loads((root / "baseline.json").read_text())
    assert result["source"]["core"] == result["sha256"]["cala-core"]
    for name, filename in files.items():
        folder = root / name
        log = folder / "run.log"
        if not log.exists() and name in ("baseline", "reopen", "work", "pace", "history", "scrollbar"):
            continue
        assert json.loads((folder / "baseline.json").read_text()) == result["source"], name
        lines = log.read_text().splitlines()
        if locked := [line.split()[-1] for line in lines if line.startswith("screen locked ")]:
            result.setdefault("screenLocked", {})[name] = locked
        if lines[-1] != "PASS":
            if name == "pace" and lines[-1] == "SKIP window invisible" and hashes(folder) == result["sha256"]:
                result["paceFailure"] = next(x for x in lines if "frame callback timeout visible=false" in x)
                continue
            raise RuntimeError(f"Incomplete benchmark: {name}")
        if name != "baseline" and hashes(folder) != result["sha256"]:
            raise RuntimeError(f"{name} was measured against another build")
        result["measurements"][name] = json.loads((folder / filename).read_text())
    if "baseline" in result["measurements"]:
        result["oldCapture"] = (root / "old-driver.sha256").read_text().split()[0]
    return result


def memory(group, phase, app):
    samples = [r for r in group if r["client"] == app and r["phase"] == phase]
    assert samples and len(samples) == len({s["trial"] for s in samples})
    for s in samples:
        assert sum(p["current"] for p in s["rows"]) == s["current"] and s["core"] > 0
    total = [(s["current"] + s["core"]) / MIB for s in samples]
    return dict(n=len(total), low=min(total), high=max(total), total=median(total),
                app=median(s["current"] / MIB for s in samples),
                core=median(s["core"] / MIB for s in samples))


def fraction(a, b):
    return (1 - b / a) * 100


def delta(a, b):
    return f"{fraction(a, b):.1f}%" if b <= a else f"增加 {-fraction(a, b):.1f}%"


def p95(values):
    return sorted(values)[ceil(len(values) * .95) - 1]


def aggregate(data):
    out = {}
    for name, (_, phases) in PHASES.items():
        if name not in data:
            continue
        group = data[name]
        n = len({r["trial"] for r in group})
        assert len(group) == 2 * len(phases) * n
        for phase, _ in phases:
            a, b = [memory(group, phase, app) for app in CLIENTS]
            assert a["n"] == b["n"] == n
            out[f"{name}/{phase}"] = dict(Electron=a, GPUI=b,
                                         savingPct=fraction(a["total"], b["total"]))
    return out


def is_front(chat):
    return bool(chat) and all(r.get("window", {}).get("active") and r["window"]["visible"] for r in chat)


def headline(result):
    """Prefer a separate fully visible cohort to a locked-screen primary run."""
    main = result["measurements"]["chat"]
    pilot = result.get("foreground", {}).get("measurements", {}).get("chat")
    if not is_front(main) and is_front(pilot):
        e, g = (memory(pilot, "session", app) for app in CLIENTS)
        return dict(label="独立前台复测", Electron=e, GPUI=g,
                    savingPct=fraction(e["total"], g["total"]))
    state = ("前台" if is_front(main) else "检测到锁屏" if "chat" in result.get("screenLocked", {}) else "前台未确认")
    return dict(label=f"主测 · {state}", **result["summary"]["chat/session"])


def graphics_table(chat):
    if not all("categories" in row for trial in chat for row in trial["rows"]):
        return []
    lines = ["", "#### 图形相关内存", "",
             "单位 MiB。这里单独看客户端进程，不含 Core。每轮先跨进程加总，再分别取各列中位数。",
             "", "| 操作 | 客户端 | 进程总占用 | graphics | IOSurface | 后两项合计 |",
             "| --- | --- | ---: | ---: | ---: | ---: |"]
    for phase, title in PHASES["chat"][1]:
        for app in CLIENTS:
            group = [r for r in chat if r["client"] == app and r["phase"] == phase]
            values = []
            for r in group:
                cats = [p["categories"] for p in r["rows"]]
                graphics = sum(c["graphics"] for c in cats)
                surface = sum(c["surface"] for c in cats)
                values.append([r["current"], graphics, surface, graphics + surface])
            assert len(values) == memory(chat, phase, app)["n"]
            cols = " | ".join(f"{median(v) / MIB:.1f}" for v in zip(*values))
            lines.append(f"| {title} | {app} | {cols} |")
    lines += ["", "总占用使用 macOS 的 `phys_footprint`。后两类来自 `footprint -f bytes` 的 Dirty 列，"
              "分别筛选以 `(graphics)` 结尾和名为 `IOSurface` 的行。它们已计入进程账目，不能再加到总数上。"
              "跨进程的共享页面可能重复计入。分类值不代表独占显存，也不能据此判定有泄漏。"]
    return lines


def chart(result, destination):
    summary = dict(result["summary"])
    # Each column is on the same scale, including Core. The labels are MiB.
    choices = [("chat/board", "看板"), ("chat/session", "120 轮会话"),
               ("chat/closed", "关闭会话 3 秒后"), ("photos/inline", "8 张图片"),
               ("photos/detail", "原图放大 200%"), ("tabs/Review", "两个网页"),
               ("source/read", "2 万行源码"), ("terminal/images", "终端 20 张图")]
    if "incremental" in result:
        choices = [(f"chat/{phase}", text) for phase, text in PHASES["chat"][1]]
    if "followup" in result:
        last = result["followup"]
        summary.update(last["summary"])
        choices = [("board/board", "千条看板"), ("board/search", "看板搜索"),
                   ("chat/session", "120 轮会话"), ("chat/scroll", "往返滚动"),
                   ("chat/closed", "关闭会话 3 秒后")]
        if "terminal" in last["measurements"]:
            choices += [("terminal/history", "终端 · 1 万行"), ("terminal/images", "终端 · 20 张图")]
    if result["headline"]["label"] == "独立前台复测":
        summary["pilot"] = result["headline"]
        choices.insert(0, ("pilot", "120 轮 · 前台复测"))
    high = max(summary[key][app]["total"] for key, _ in choices for app in CLIENTS)
    n = summary["chat/session"]["GPUI"]["n"]
    colors = ("#8292aa", "#13775d")
    height = 100 + len(choices) * 69
    content = [f'<svg xmlns="http://www.w3.org/2000/svg" width="890" height="{height}" viewBox="0 0 890 {height}" role="img" aria-labelledby="title">',
               '<title id="title">Cala 客户端和 Core 的内存，单位 MiB</title>',
               f'<rect width="890" height="{height}" fill="#fafbfc" rx="18"/>',
               '<g font-family="-apple-system,BlinkMacSystemFont,PingFang SC,Microsoft YaHei,sans-serif" fill="#192236">']
    def label(x, y, value, size=16, weight=500, color="#192236", anchor="start"):
        content.append(f'<text x="{x}" y="{y}" fill="{color}" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}">{value}</text>')
    locks = result.get("followup", result).get("screenLocked", {})
    label(28, 40, "Cala 桌面内存" + ("  ·  采样期间检测到锁屏" if locks else ""), 24, 650)
    count = f"前台 {summary['pilot']['GPUI']['n']} 次，其余 " if "pilot" in summary else ""
    label(28, 65, f"客户端和 Core 总计  ·  {count}{n} 轮中位数  ·  MiB", 15, 450, "#596679")
    for i, app in enumerate(CLIENTS):
        x = 612 + i * 136
        content.append(f'<rect x="{x}" y="30" width="15" height="15" rx="4" fill="{colors[i]}"/>')
        label(x + 22, 44, app)
    for j, (key, name) in enumerate(choices):
        y = 98 + j * 69
        label(28, y + 24, name, 17)
        row = summary[key]
        for i, app in enumerate(CLIENTS):
            value = row[app]["total"]
            width = round(value / high * 493, 1)
            pos = y + i * 23
            content.append(f'<rect x="200" y="{pos}" width="{width}" height="16" rx="4" fill="{colors[i]}"/>')
            label(208 + width, pos + 14, f"{value:.0f}", 16, 600, colors[i] if i else "#4d5f78")
        label(857, y + 25, f"{-row['savingPct']:+.1f}%", 18, 650, colors[1], "end")
    content += ['</g>', '</svg>']
    xml = "\n".join(content)
    ET.fromstring(xml)
    destination.write_text(xml + "\n")


def package_runs(directory):
    from hashlib import sha256
    import tarfile
    import zipfile
    runs = {}
    for os, bundle, prefix in [
        ("mac", "Cala-GPUI-macOS-arm64.zip", "Cala GPUI.app/Contents/MacOS/"),
        ("linux", "Cala-GPUI-Linux-arm64.tar.gz", "Cala-GPUI-Linux-arm64/bin/"),
    ]:
        path = directory / "delivery" / bundle
        qa = directory / "qa" / ("packaged-" + os)
        run = json.loads((qa / "bootstrap.json").read_text())
        assert run["coreReadyMs"] > 0 and all(run[k] for k in ("coreReused", "cli", "stopped"))
        with (zipfile.ZipFile(path) if os == "mac" else tarfile.open(path)) as archive:
            for key in ("cala-desktop", "cala-core"):
                name = prefix + key
                binary = archive.read(name) if os == "mac" else archive.extractfile(name).read()
                assert sha256(binary).hexdigest() == run["sha256"][key], (os, key)
        run["archive"] = dict(name=bundle, size=path.stat().st_size, sha256=sha256(path.read_bytes()).hexdigest())
        if os == "mac":
            run["smoke"] = json.loads((qa / "package-smoke.json").read_text())
            assert len(run["smoke"]) == 3 and min(run["smoke"]) > 0
        runs[os] = run
    return runs


def runtime_table(result):
    raw = result["runtime"]
    for key in ("cala-core", "capture"):
        assert raw["sha256"][key] == result["sha256"][key]
    assert raw["sha256"]["package"] == result["packages"]["mac"]["sha256"]["cala-desktop"]
    trials = raw["trials"]
    assert trials >= 3 and len(raw["rows"]) == 8 * trials
    cases = [
        ("Electron", "stock", "直接启动，系统缩放"),
        ("GPUI", "package", "解压后的应用直接启动"),
        ("GPUI", "capture", "采集程序"),
        ("Electron", "scaled", "直接启动，指定 2 倍缩放"),
        ("Electron", "playwright", "2 倍缩放，Playwright"),
        ("Electron", "reload", "同上，切换中文浅色并重新加载"),
    ]
    lines = [
        "", "### Mac · 去掉测试驱动后还省多少", "",
        f"同一组 120 轮测试数据，每种方式独立启动 {trials} 次，交替正序、逆序。"
        "先比较看板。Electron 直接启动本仓库的生产资源，GPUI 直接启动交付版本。"
        "两份直接启动的程序没有连接 Playwright 或界面采集程序。用本地中转确认 Core 成功返回看板数据，"
        f"等待至少 {raw['holdMs']/1000:g} 秒后，对整个客户端进程树取物理占用。"
        "前两行保留程序默认窗口，其他行用于辨别缩放、驱动和重新加载的影响。单位 MiB。",
        "", "| 客户端 | 看板启动方式 | 客户端 | 含 Core | 范围 |",
        "| --- | --- | ---: | ---: | ---: |",
    ]
    values = {}
    for app, mode, title in cases:
        for stage in (("board", "session") if mode in ("playwright", "reload") else ("board",)):
            name = f"{mode}-{stage}"
            stats = memory(raw["rows"], name, app)
            assert stats["n"] == trials
            assert all(s["elapsed"] >= raw["holdMs"] - 3 for s in raw["rows"] if s["phase"] == name)
            values[name] = stats
            if stage == "board":
                lines.append(f"| {app} | {title} | {stats['app']:.1f} | {stats['total']:.1f} | "
                             f"{stats['low']:.1f}–{stats['high']:.1f} |")
    a, b = (values[name + "-board"]["total"] for name in ("stock", "package"))
    lines += [
        "", f"直接启动看板，含 Core 的中位数从 **{a:.1f}** 变为 **{b:.1f} MiB**，降幅 **{delta(a, b)}**。"
        "系统默认语言、窗口内容区、采样时机和缩放都可能影响数值，不能把两种启动方式的全部差额归因于驱动。",
        "", "另在后两组用 Playwright 打开同一会话，核对末条消息并等待相同时长。"
        f"不重新加载时含 Core 为 {values['playwright-session']['total']:.1f} MiB，"
        f"重新加载后为 {values['reload-session']['total']:.1f} MiB。"
        "未使用系统级输入权限，因此没有测到完全去掉驱动后打开会话的内存。"
    ]
    return lines


def packages_table(runs):
    lines = ["", "## 交付包验证", "",
             "解压发布包，在独立空目录启动，每个平台各测一次，每次探测间隔约 200 ms。Core 就绪时间包含轮询等待。核对包内客户端与 Core 的 SHA-256，"
             "验证 CLI、发送 SIGTERM 结束客户端进程后重启仍复用同一 Core，以及用包内浏览器脚本填写、点击和截图。", "",
             "| 平台 | 压缩包 | Core 就绪 | CLI | 复用 Core | 本地网页 |",
             "| --- | ---: | ---: | --- | --- | --- |"]
    for os, label in [("mac", "macOS arm64"), ("linux", "Linux arm64")]:
        run = runs[os]
        browser = "通过" if run.get("browser") else "未运行"
        lines.append(f"| {label} | {run['archive']['size']/MIB:.1f} MiB | {run['coreReadyMs']} ms | 通过 | 通过 | {browser} |")
    values = [n / MIB for n in runs["mac"]["smoke"]]
    lines += ["", "另用 Mac 正式可执行文件连接隔离的已预热 Core，连续启动三次。启动 3.2 秒后读取客户端物理占用，依次为 "
              + "、".join(f"{v:.1f}" for v in values) + f" MiB，中位数 **{median(values):.1f} MiB**。"
              "此处只确认进程仍在运行及其占用，未验证首次呈现时间。"]
    return lines


def by_process(row):
    # The same categories drive the static columns and the interactive samples.
    main = "Browser" if row["client"] == "Electron" else "GPUI"
    parts = [0, 0, 0, 0, row["core"]]
    roles = {main: 0, "Tab": 1, "WebContent": 1, "GPU": 2}
    for item in row["rows"]:
        parts[roles.get(item["type"], 3)] += item["current"]
    assert sum(parts) == row["current"] + row["core"]
    return parts


def phase_samples(result):
    # Keep visible and locked samples distinct, even for the same workload.
    groups = []
    latest = result.get("followup", {})
    for key, (label, phases) in PHASES.items():
        batch = latest if key in latest.get("measurements", {}) else result
        data = batch["measurements"]
        if key not in data:
            continue
        stages = []
        for name, caption in phases:
            rows = [dict(app=s["client"], trial=s["trial"], bytes=by_process(s))
                    for s in data[key] if s["phase"] == name]
            stages.append(dict(name=name, label=caption, rows=rows))
        if key in batch.get("screenLocked", {}):
            label = ("千条看板" if key == "board" else label) + " · 锁屏"
        groups.append(dict(name=key, label=label, stages=stages))
    if result["headline"]["label"] == "独立前台复测":
        pilot = result["foreground"]["measurements"]["chat"]
        stages = [dict(name=name, label=caption,
                       rows=[dict(app=s["client"], trial=s["trial"], bytes=by_process(s))
                             for s in pilot if s["phase"] == name]) for name, caption in PHASES["chat"][1]]
        groups.insert(0, dict(name="foreground", label="120 轮会话 · 早期前台", stages=stages))
    return groups


def processes(data, summary, samples):
    """Group like processes within a trial before taking the median."""
    groups = {g["name"]: g for g in samples}

    lines = ["", "## 内存用在哪里", "",
             "按进程角色汇总每一轮，再取各列中位数，单位 MiB。网页包括 Chromium 渲染进程或 WebKit 内容进程。"
             "GPUI 的普通界面和 Metal 绘制在主进程内，打开内嵌网页后还会使用 WebKit 的辅助进程。", "",
             "| 场景 | 客户端 | 主进程 | 网页 | 独立 GPU 进程 | 其他辅助进程 | Core |",
             "| --- | --- | ---: | ---: | ---: | ---: | ---: |"]
    for key, phase, title in [("foreground", "session", ""), ("chat", "session", ""),
                              ("board", "board", ""), ("terminal", "history", "终端 · 1 万行"),
                              ("terminal", "images", "终端 · 20 张图"), ("tabs", "Review", "两个网页"), ("tabs", "idle", "关闭网页后静置")]:
        if key not in groups:
            continue
        if key == "terminal" and "锁屏" in groups[key]["label"]:
            title += " · 锁屏"
        title = title or groups[key]["label"]
        rows = next(s["rows"] for s in groups[key]["stages"] if s["name"] == phase)
        for app in CLIENTS:
            values = [median(part) / MIB for part in zip(*(s["bytes"] for s in rows if s["app"] == app), strict=True)]
            lines.append(f"| {title} | {app} | " + " | ".join(f"{v:.1f}" for v in values) + " |")
    if "tabs" not in data:
        lines += ["", "各列分别取中位数，合计可能与总量中位数略有差异。独立 GPU 进程的读数包含合成资源。"]
        return lines
    idle = [r for r in data["tabs"] if r["client"] == "GPUI" and r["phase"] == "idle"]
    gpu = sum(any(p["type"] == "GPU" for p in r["rows"]) for r in idle)
    web = sum(any(p["type"] == "WebContent" for p in r["rows"]) for r in idle)
    lines += ["", f"GPUI 关闭两个网页并静置后，{len(idle)} 轮中仍能看到 WebKit 内容进程的有 {web} 轮，"
              f"能看到 WebKit GPU 进程的有 {gpu} 轮。独立 GPU 进程的物理占用包含合成等资源，不能按显存解读。"
              "各列中位数相加可能与合计中位数不同。"]
    key_phases = ["chat/board", "chat/session", "preferences/settings", "photos/inline", "tabs/Checkout",
                  "tray/ready", "markdown/read", "source/read", "terminal/shell"]
    under = [k for k in key_phases if summary[k]["savingPct"] < 40]
    def label(key):
        scenario, stage = key.split("/")
        name, phases = PHASES[scenario]
        return name + " · " + dict(phases)[stage]
    worst = min(key_phases, key=lambda k: summary[k]["savingPct"])
    lines += ["", f"**常用场景内存门槛**　含 Core 的中位数节省至少 40% 的有 "
              f"{len(key_phases) - len(under)} / {len(key_phases)} 项。"
              "选取看板、长会话、通用设置、行内图片、单个网页、附件预览就绪、Markdown 预览、源码着色和终端启动。"
              f"降幅最小的是{label(worst)}，{delta(*[summary[worst][app]['total'] for app in CLIENTS])}。"
              + ("未达标的有" + "、".join(map(label, under)) + "。" if under else "")]
    return lines


def tables(summary):
    lines = []
    for key, (caption, phases) in PHASES.items():
        if f"{key}/{phases[0][0]}" not in summary:
            continue
        lines += [
            "", f"### {caption}", "",
            "| 场景 | Electron 含 Core | GPUI 含 Core | 节省 | 仅客户端，Electron → GPUI |",
            "| --- | ---: | ---: | ---: | ---: |",
        ]
        for phase, text in phases:
            row = summary[f"{key}/{phase}"]
            a, b = (row[app] for app in CLIENTS)
            lines.append(f"| {text} | {a['total']:.1f} | {b['total']:.1f} | "
                         f"{delta(a['total'], b['total'])} | {a['app']:.1f} → {b['app']:.1f} |")
        if key == "board":
            lines += ["", "在同一隔离 Core 中通过接口新建 20 个项目，每个项目 50 个未启动任务的 Topic。"
                      "在全部项目中搜索最早创建的一项，用回车定位到只有 50 项的项目看板。"
                      "三次取样均保留全部数据，未启动 Agent。此项额外观察大看板，不改变常用场景的内存门槛。"]
        if key == "terminal":
            lines += ["", "在独立的终端中输出 1 万行带颜色的中文文本，再用 Kitty 协议载入 20 张 1024 × 1024 图片。"
                      "统计桌面进程和 Core，未计入终端 shell 和命令进程。"]
        if key == "markdown":
            lines += ["", "在隔离工作区打开同一个 210,130 字节文件，包含加粗、中文和数字。滚轮每次 86 像素，确认离开开头、尚未到末尾，随后查找唯一的末段文本。两端都验证命中和滚动位置。无截图。"]
        if key == "source":
            lines += ["", "在隔离的 Git 工作区生成 1,208,893 字节的 Rust 常量与中文注释。使用同一 Core 打开同一文件，确认着色完成、末行可见，再切到编辑。各阶段记录进程占用，等待时间不计作打开耗时。"]
        if key == "tray":
            lines += ["", "8 个独立文件，每个含 560 段中文。自动检查 CSS 色块和本地请求计数。空表单采样后至放入文件约 9 秒后，每约 100 毫秒通过 proc_pid_rusage 读取同一时刻各进程的物理占用。表中最高值是各轮合计采样峰值的中位数，可能漏掉更短的峰值。包含短暂存在的 WebKit 子进程。"]
    return lines

def capacity_readings(data):
    """Within a launch, use the median of each steady interval before comparing trials."""
    groups = {}
    expected = set(range(1, data["trials"] + 1))
    for r in data["runs"]:
        count, goal, app = r["count"], r["target"], r["client"]
        assert count >= goal and (goal or count == 0)
        group = groups.setdefault(goal, dict(count=count, turns=r["turns"], Electron={}, GPUI={}))
        assert (count, r["turns"]) == (group["count"], group["turns"])
        assert app in CLIENTS and r["trial"] not in group[app]
        marks, scans = r["markers"], r["samples"]

        def period(start, end):
            rows = [s for s in scans if start <= s["ms"] < end]
            assert len(rows) >= 3
            return {"app": median(s["current"] for s in rows) / MIB,
                    "total": median(s["current"] + s["core"] for s in rows) / MIB}

        result = {"board": period(marks["board"], marks["first" if goal else "end"])}
        if goal:
            assert [*marks] == ["board", "first", "reading", "back", "warm", "repeat", "closed", "end"]
            assert marks["end"] - marks["closed"] >= data["settle"] - 150
            result.update(reading=period(marks["reading"], marks["back"]),
                          warm=period(marks["warm"], marks["repeat"]),
                          after=period(marks["end"] - 5000, marks["end"]),
                          peak=max(s["current"] for s in scans) / MIB)
            result["change"] = result["after"]["app"] - result["warm"]["app"]
        group[app][r["trial"]] = result
    for group in groups.values():
        assert all(set(group[app]) == expected for app in CLIENTS)
    return groups


def source_runs(folders):
    versions = {}
    for version, folder in zip(("before", "after"), folders):
        rows = json.loads((folder / "performance.json").read_text())
        digest = (folder / "binaries.sha256").read_text().split()[0]
        assert len(digest) == 64 and int(digest, 16)
        phases = PHASES["source"][1]
        assert [(r["trial"], r["phase"]) for r in rows] == [
            (i, key) for i in range(1, 4) for key, _ in phases
        ], folder
        assert all(r["client"] == "GPUI" and len(r["rows"]) == 1 and
                   r["rows"][0]["peak"] >= r["current"] > 0 for r in rows), folder
        versions[version] = dict(sha256=digest, samples=rows)
    assert versions["before"]["sha256"] != versions["after"]["sha256"]
    return versions


def photo_runs(directory, *, expand=False):
    builds = {Path(file).name: sha for sha, file in
              (line.split() for line in (directory / 'hashes.txt').read_text().splitlines())}
    names = ("cubic", "mip") if expand else ("system", "mapped")
    phases = ["board", "inline", "detail", "returned"]
    if expand:
        phases += ["expanded", "collapsed"]
    phases.append("closed")
    trials = len(list(directory.glob(f"photo-memory-{names[0]}-*.json")))
    assert trials >= 3 and len(list(directory.glob(f"photo-memory-{names[1]}-*.json"))) == trials
    versions = {}
    for name in names:
        samples = []
        for i in range(1, trials + 1):
            trial = json.loads((directory / f"photo-memory-{name}-{i}.json").read_text())
            assert [r["phase"] for r in trial] == phases
            assert all(r["client"] == "GPUI" and len(r["rows"]) == 1 and
                       0 < r["current"] <= r["rows"][0]["peak"] for r in trial)
            assert all(a["clientCPUms"] <= b["clientCPUms"] for a, b in zip(trial, trial[1:]))
            for item in trial:
                item["trial"] = i
            samples.append(trial)
        digest = builds["capture-" + name if expand else name]
        versions[name] = {"sha256": digest, "samples": samples}
    assert versions[names[0]]["sha256"] != versions[names[1]]["sha256"]
    return versions


def sampling_table(versions):
    trials = len(versions["mip"]["samples"])
    lines = [
        "", "### 放大行内图片后的细节与内存", "",
        f"Mac 上两版 GPUI 只更换 PNG 缩图算法，各 {trials} 轮，逐轮交换先后顺序。打开 8 张 3000 × 2000 PNG，"
        "放大一张至 200%，退出预览后展开会话。图片宽度由 399 px 变为 660 px，2.1 秒后采样，再恢复宽度。"
        "只统计 GPUI 客户端。表内内存为物理足迹中位数，单位 MiB。峰值包含打开原图的阶段。", "",
        "| 缩图算法 | 展开前 | 展开后 | 恢复宽度 | 退出会话 | 进程峰值 | 展开期间 CPU |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for key, label in (("cubic", "三次插值"), ("mip", "两级采样")):
        runs = versions[key]["samples"]
        values = [median(t[i]["current"] for t in runs) / MIB for i in range(3, 7)]
        peak = median(max(r["rows"][0]["peak"] for r in t) for t in runs) / MIB
        cpu = median(t[4]["clientCPUms"] - t[3]["clientCPUms"] for t in runs)
        lines.append(f"| {label} | " + " | ".join(f"{v:.1f}" for v in [*values, peak]) + f" | {cpu:.0f} ms |")
    lines += ["", "两版都只保留少量扫描行。新算法在接近原图尺寸时混合原始采样与半尺寸采样，"
              "更小的缩略图仍使用三次插值抑制摩尔纹。[查看细纹对照](compare.html#photo-expanded)。"
              "CPU 是展开期间进程累计用时，精度约 10 ms，不能据此判定微小差异。"]
    return lines


def photo_table(versions):
    trials = len(versions['mapped']['samples'])
    lines = [
        "", "### 大图关闭后的内存", "",
        f"同一轮优化前后的 GPUI 发布构建各 {trials} 次，交替启动。"
        "读取 8 张 3000 × 2000 PNG，查看一张原图并放大到 200%，关闭预览再退出会话。"
        "下表取客户端单进程的中位数，单位 MiB。CPU 列为从看板到退出会话的累计处理器时间。", "",
        "| 内存分配 | 看板 | 缩略图 | 原图 | 关闭预览 | 退出会话 | 进程峰值 | CPU |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for key, label in (("system", "系统默认"), ("mapped", "大块单独映射")):
        samples = versions[key]["samples"]
        values = [median(t[i]["current"] for t in samples) / MIB for i in range(5)]
        peak = median(max(r["rows"][0]["peak"] for r in t) for t in samples) / MIB
        cpu = median(t[-1]["clientCPUms"] - t[0]["clientCPUms"] for t in samples)
        lines.append(f"| {label} | " + " | ".join(f"{v:.1f}" for v in [*values, peak]) + f" | {cpu:.0f} ms |")
    lines += [
        "", "另一次诊断中，关闭后 vmmap 仍记录 46.8 MiB 已空闲的大块内存，"
        "heap 已找不到那块原图。macOS 桌面进程现在对至少 1 MiB 且对齐不超过 4096 字节的 Rust 分配使用"
        "匿名内存映射，释放时解除映射。这也影响文档和会话等大缓冲区。"
        "未测物理内存紧张时的系统回收行为。CPU 时间包含等待时的后台处理，取自 ps，精度约 10 ms。",
    ]
    return lines


def source_table(versions):
    lines = ["", "### 单独复测 · 代码预览和编辑", "",
             "Mac 上打开同一份 2 万行 Rust 文件，在预览和编辑之间共享语法规则和着色结果。"
             "两版 GPUI 发布构建各启动 3 次，先旧后新。下表只统计客户端的 phys_footprint 中位数，单位 MiB。", "",
             "| 步骤 | 共享前 | 共享后 | 变化 |", "|---|---:|---:|---:|"]
    for key, label in PHASES["source"][1] + [("peak", "进程峰值")]:
        def measure_version(samples):
            if key == "peak":
                return median(max(r["rows"][0]["peak"] for r in samples if r["trial"] == i)
                              for i in range(1, 4)) / MIB
            return median(r["current"] for r in samples if r["phase"] == key) / MIB
        before, after = (measure_version(versions[v]["samples"]) for v in ("before", "after"))
        lines.append(f"| {label} | {before:.1f} | {after:.1f} | {after-before:+.1f} |")
    lines += ["", "差距主要出现在关掉文件之后，编辑时和峰值几乎没变。两版之间还统一了等宽数字并调整了输入法测试，"
              "这组对比不能单独证明语法着色的因果贡献。最终版本与 Electron 的比较见上表。"]
    return lines


def capacity_table(data):
    groups = capacity_readings(data)
    n, cycles, seconds = data["trials"], data["cycles"], data["settle"] / 1000
    launch = (f"两端分别冷启动 {n} 次，轮换先后顺序。" if n > 1
              else "本轮仅复查万事件会话，各冷启动一次。单轮结果只能用于发现明显回归。")
    lines = ["", "## 会话长度与反复开关", "",
             launch + "每秒从系统读取客户端进程树和 Core 的物理足迹。两端读取同一条会话。"
             "点击后确认已到最新一轮，再读约 4 秒。下表按稳定区间取中位数。单位 MiB。", "",
             "| 事件数 | 位置 | Electron | GPUI | 客户端减少 | Electron 含 Core | GPUI 含 Core | 含 Core 减少 |",
             "|---:|---|---:|---:|---:|---:|---:|---:|"]
    for goal, group in sorted(groups.items()):
        for stage in (("board", "reading") if goal else ("board",)):
            label = "会话末尾" if stage == "reading" else "项目看板" if goal else "空工作区"
            (a, ac), (b, bc) = [[median(t[stage][key] for t in group[app].values())
                                 for key in ("app", "total")] for app in CLIENTS]
            lines.append(f"| {group['count']:,} | {label} | {a:.1f} | {b:.1f} | {delta(a, b)} |"
                         f" {ac:.1f} | {bc:.1f} | {delta(ac, bc)} |")
    lines += ["", f"首次关闭回到看板后等约 1 秒，读约 4 秒作为预热基线。每次启动再开关 {cycles} 次，"
              f"最后一次关闭后静置 {seconds:g} 秒，取最后 5 秒。下表只算客户端，差值按同一次启动配对。"
              "峰值为每次启动中最高采样的中位数，可能漏掉短于一秒的尖峰。", "",
              "| 事件数 | 客户端 | 预热 | 最高采样 | 静置后 | 相对预热 | 最差一轮变化 |",
              "|---:|---|---:|---:|---:|---:|---:|"]
    for goal, group in sorted(groups.items()):
        if not goal:
            continue
        for app in CLIENTS:
            rows = list(group[app].values())
            warm, after = [median(t[k]["app"] for t in rows) for k in ("warm", "after")]
            diffs = [t["change"] for t in rows]
            peak = median(t["peak"] for t in rows)
            lines.append(f"| {group['count']:,} | {app} | {warm:.1f} | {peak:.1f} | {after:.1f} |"
                         f" {median(diffs):+.1f} | {max(diffs):+.1f} |")
    if 10000 in groups:
        long = groups[10000]
        a, b = [list(long[k].values()) for k in CLIENTS]
        aa, ba = [median(t["reading"]["app"] for t in rows) for rows in (a, b)]
        ac, bc = [median(t["reading"]["total"] for t in rows) for rows in (a, b)]
        ap, bp = [median(t["peak"] for t in rows) for rows in (a, b)]
        retained = max(t["change"] for t in b)
        tests = [
            ("客户端稳态节省 ≥25%", fraction(aa, ba) >= 25, delta(aa, ba)),
            ("含 Core 稳态节省 ≥40%", fraction(ac, bc) >= 40, delta(ac, bc)),
            ("关闭后每轮相对预热增加 ≤50 MiB", retained <= 50, f"{retained:+.1f} MiB"),
            ("客户端最高采样中位数不升", bp <= ap, f"{ap:.1f} → {bp:.1f} MiB")]
        lines += ["", f"**长会话验收**　{long['count']:,} 个事件，含初始记录及 {long['turns']:,} 次追问。", ""]
        for label, passed, actual in tests:
            lines.append(f"- {'通过' if passed else '未通过'}　{label}，实测 {actual}。")
        lines += ["", "比较对象是当前仓库的 Electron。原研究还要求与专门优化后的 Electron 再比，"
                  "该项未测。本组验证进入会话末尾与回收，未遍历全部历史，也不能证明全天运行没有泄漏。"]
    return lines


def history_table(data):
    """Compare each new process only against its own first visit to all chats."""
    n, passes, rest = data["count"], data["passes"], data["rest"]
    assert passes >= 2 and rest >= 6300
    trials = {app: {} for app in CLIENTS}
    for r in data["runs"]:
        m, samples = r["markers"], r["samples"]
        assert m["end"] - m[f"closed{passes}"] >= rest - 150
        assert all(m[f"start{i}"] < m[f"closed{i}"] for i in range(1, passes + 1))

        def segment(end, key="current"):
            rows = [s[key] for s in samples if end - 5000 <= s["ms"] < end]
            assert len(rows) >= 3
            return median(rows) / MIB

        row = dict(board=segment(m["start1"]), first=segment(m["start2"]),
                   last=segment(m[f"closed{passes}"] + 6300),
                   peak=max(s["current"] for s in samples) / MIB,
                   settled=segment(m["end"]), core=segment(m["end"], "core"))
        row["change"] = row["settled"] - row["first"]
        assert r["trial"] not in trials[r["client"]]
        trials[r["client"]][r["trial"]] = row

    lines = ["", "### 轮流查找不同会话", "",
             f"另建 {n} 个已完成的会话，每个含一次发起与 {data['turns']} 次追问。"
             f"从看板按订单号检索，逐个打开含该条消息的会话并返回。"
             f"按相同顺序走 {passes} 遍，每次启动共打开 {n * passes} 次，最后静置 {rest/1000:g} 秒。"
             f"两端各独立启动 {data['trials']} 次，轮换先后。测试期间没有运行中的 Agent。",
             "", "| 客户端 | 看板 | 首遍后 | 末遍后 | 最高采样 | 静置后 | 较首遍 | 最差变化 | 静置后 Core |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for client, group in trials.items():
        assert set(group) == set(range(1, data["trials"] + 1))
        rows = list(group.values())
        values = [median(x[key] for x in rows) for key in ("board", "first", "last", "peak", "settled")]
        delta = [r["change"] for r in rows]
        lines.append(f"| {client} | " + " | ".join(f"{v:.1f}" for v in values)
                     + f" | {median(delta):+.1f} | {max(delta):+.1f} | {median(x['core'] for x in rows):.1f} |")
    return lines + ["", "单位 MiB。末列单列 Core，其余只含客户端。各遍结束后先等 1.3 秒，再测 5 秒。"
                    "静置后取最后 5 秒。表格为中位数，变化量按同一次启动配对，最差变化取最大值。"
                    "这组覆盖不同会话的缓存累积，不能证明长期开着应用没有泄漏。"]


def logs(data):
    lines = [
        "", "## 96 万行折叠日志", "",
        "各跑 1 次。160 轮，每轮 6,000 行。两组分别使用重复中文日志和每轮不同的定长字符。先从底部翻到最早一轮，再返回末轮，最后退出会话。每列均含 Core，单位 MiB。",
        "",
        "| 负载 | 客户端 | 打开 | 顶部 | 返回末轮 | 退出 | 最高采样 |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for key, title in (("logs", "重复日志"), ("unique", "不同日志")):
        for name, app in (("electron-" + key, "Electron"), (key, "GPUI")):
            run = data[name]
            assert run["turns"] == 160 and run["linesPerTurn"] == 6000
            assert run["unique"] == (key == "unique")
            rows = run["records"]
            total = {k: (v["client"]["current"] + v["core"]["current"]) / MIB for k, v in rows.items()}
            high = max(total.values())
            lines.append(f"| {title} | {app} | {total['start']:.1f} | {total['up7']:.1f} "
                         f"| {total['down7']:.1f} | {total['closed']:.1f} | {high:.1f} |")
    loaded = max((r.get("loaded") or 0) / MIB for r in data["unique"]["records"].values())
    lines += [
        "",
        "GPUI 达到约 16 MiB 的消息预算或 1,024 行消息对象后，从视口外按完整轮次回收，目标约 10 MiB 或 640 行。"
        f"不同日志组已加载消息的最高采样为 {loaded:.1f} MiB。这是消息对象估算，排除字形、GPU 和其他缓存，不能当作整个进程的上限。",
        "",
        "检查了两端往返终点和退出。GPUI 同时校验返回后事件锚点及偏移，Electron 核对首尾消息和距底部的距离。"
        "最高采样只反映已记录的时刻，不代表系统峰值。按页加载、压缩和释放在采样之间仍可能产生更高瞬时占用。",
    ]
    return lines


def stream(data):
    rows = data["stream"]
    lines = [
        "", "## 流式输出", "",
        "测试程序每 85 ms 发一段，共 72 段，第 37 段前暂停 2.9 秒。计时从 Core 记录事件到本地 HTTP 转发器完成响应，未包含界面排版和显示。表中数值取各轮中位数，单位 ms。",
        "",
        "| 客户端 | 每轮 p50 | 每轮 p95 | 暂停后首段 | 轮询数 |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for app in CLIENTS:
        batch = [r for r in rows if r["client"] == app]
        assert all(len(r["ms"]) == 72 for r in batch)
        stats = [median(r[key] for r in batch) for key in ("p50", "p95", "resume")]
        qs = median(len(r["requests"]) for r in batch)
        lines.append(f"| {app} | {stats[0]:g} | {stats[1]:g} | {stats[2]:g} | {qs:g} |")
    status = []
    for client in CLIENTS:
        focus = [all(r["focus"]) for r in rows if r["client"] == client]
        status.append(f"{client} {sum(focus)} / {len(focus)}")
    lines += [
        "",
        f"始末两次均报告前台的轮数为{'，'.join(status)}。Electron 记录文档焦点，GPUI 记录窗口活跃且可见。"
        "可见的 GPUI 会话收到增量时使用 120 ms / 300 ms 间隔，在安静期或窗口被遮挡时退回工作区定时器。"
        "前后台条件不一致时，不能据此判定哪个客户端前台输出更快。",
    ]
    if "baseline" in data:
        old = data["baseline"]
        lines += ["", f"保留的旧版 GPUI 采集程序用同一方法记录到 p50 {median(r['p50'] for r in old):g} ms、"
                  f"p95 {median(r['p95'] for r in old):g} ms。前台调度策略的收益需在可见窗口另测。"]
    return lines


def scrollbar_table(data):
    runs = data["runs"]
    assert data["turns"] == 120 and runs
    shifts, extents, midpoints, contents = [], [], [], []
    for run in runs:
        e, g = run["e"], run["g"]
        h, _, maximum = e["initial"]["scroll"]
        assert maximum > h == g["initial"]["scroll"][0]
        extents.append((maximum, g["initial"]["scroll"][2]))
        assert abs(extents[-1][1] / maximum - 1) <= .05
        midpoints.append(tuple(client["middle"]["scroll"][1] for client in (e, g)))
        x, y = midpoints[-1]
        assert maximum * .4 < x < maximum * .6 and abs(x - y) <= h / 8
        for key in ("initial", "middle", "tail"):
            source, top = e[key]["visible"][0]
            event, origin, offset = g[key]["visible"][0]
            assert source in (origin, event)
            if key == "middle":
                contents.append(abs(top - offset))
        assert not g["middle"]["anchor"][2] and g["tail"]["anchor"][2]
        assert g["tail"]["anchor"][0] == g["initial"]["anchor"][0]
        assert abs(e["tail"]["scroll"][1] - e["tail"]["scroll"][2]) <= 1
        assert e["earlier"]["rows"] > e["initial"]["rows"]
        held = g["held"][1]
        assert g["earlier"]["first"] < held["first"] and held["visible"]
        for event, _, top in held["visible"]:
            after = [y for i, _, y in g["earlier"]["visible"] if i == event]
            assert len(after) == 1
            shifts.append(abs(top - after[0]))
        for client in (e, g):
            assert abs(client["earlier"]["scroll"][1] - client["wheel"]["scroll"][1] - 42) <= 1
    assert max(shifts) <= 1
    def pair(values):
        return " | ".join(f"{median(items):.1f}" for items in zip(*values))
    return [
        "", "### 滚动条拖动与翻页", "",
        f"Mac 两端各 {len(runs)} 轮，使用同一段 120 轮会话，将系统滚动条设为始终显示，仅对测试进程生效。"
        "下表为中位数，单位为逻辑像素。", "",
        "| 操作 | Electron | GPUI |", "|---|---:|---:|",
        f"| 初次打开，可滚动距离 | {pair(extents)} |",
        f"| 滑块从 y=714 拖至 463，距已加载内容顶部 | {pair(midpoints)} |", "",
        f"初次打开、拖到中段、再滚回底部时，两端首条可见消息的 Core 编号一致。"
        f"中段同一条消息的起点最多相差 {max(contents):.1f} px。"
        "初始距离偏差上限为 5%，中段滚动量差值上限为视口高度的 1/8。", "",
        f"继续拖到顶部后，两端均加载更早的消息。GPUI 在松开时对齐原消息，"
        f"{len(shifts)} 条次正文纵向偏移最大为 {max(shifts):g} px，验收上限 1 px。"
        "Electron 按消息组逐批显示，GPUI 按 Core 事件页进入虚拟列表。"
        "补页后两端显示的首条消息和滚动范围可能不同，后续 42 px 滚轮输入均生效。",
    ]


def paging_table(data):
    runs = data["runs"]
    assert data["turns"] == 120 and runs
    observed, events, worst = 0, 0, 0
    for run in runs:
        shifts = []
        for page in run["pages"]:
            (start, rows), (end, new) = page["before"], page["after"]
            assert start[0] > end[0] and rows
            for event, _, y in rows:
                same = [y1 for e, _, y1 in new if e == event]
                assert len(same) == 1
                shifts.append(abs(y - same[0]))
        assert len(shifts) == run["matched"] and max(shifts) == run["max"]
        observed += len(run["pages"])
        events += len(shifts)
        worst = max(worst, max(shifts))
    return [
        "", "### 补历史时正文是否跳动", "",
        f"Mac GPUI 单独启动 {len(runs)} 次，每次打开 120 轮、每轮 6,000 行不同工具输出的会话。"
        "每隔 380 ms 向上发送 2,700 px 滚动量，让阅读位置抵达已加载内容的开头。"
        "两次布局之间没有新输入，按 Core 事件 ID 核对补页前每条可见消息的正文起点。", "",
        f"实测 {observed} 次补页，{events} 条次可见消息全部找回。最大垂直偏移 **{worst:g} 逻辑像素**，"
        "验收上限 2 像素。这里记录列表布局坐标，未测显示器成像，也未用它推算 Electron 的表现。"
        "这组测试会额外布局，内存与帧间隔另测。",
    ]


def timing(result):
    data = result["measurements"]
    draw = [v / 1000 for s in data["chat"] for v in s.get("dispatchDrawUs", [])]
    raf = [v for s in data["chat"] for v in s.get("rafMs", [])]
    lines = [
        "", "## 输入与滚动", "",
        f"内存轮次的 GPUI 事件派发到生成绘制指令 p95 为 {p95(draw):.2f} ms（{len(draw)} 次），"
        f"Electron 的动画回调间隔 p95 为 {p95(raf):.2f} ms（{len(raf)} 次）。"
        "两个计时起点不同，不可直接相除。都没有测到显示器实际呈现。实际 60 Hz 显示器的验收目标是滚动帧间隔 p95 ≤ 20 ms、超过 33 ms 的帧占比 < 1%。",
    ]
    lines += window_timings(result)
    if "foreground" in result:
        pilot = result["foreground"]
        lines += ["", "### 前台复测", "",
                  f"独立批次的 GPUI 测试程序指纹为 `{pilot['sha256']['capture'][:12]}`，"
                  "与主批次使用相同的 Mac、Electron 包、Core 和基准提交。"
                  "各批次的 GPUI 构建指纹单列。前台结果单列，不补入主批次。"]
        measurements = pilot["measurements"]
        if chat := measurements.get("chat"):
            lines += ["", "| 操作 | Electron 含 Core | GPUI 含 Core | 减少 |",
                      "| --- | ---: | ---: | ---: |"]
            for phase, name in PHASES["chat"][1]:
                e, g = (memory(chat, phase, app) for app in CLIENTS)
                assert e["n"] == g["n"] >= 3
                lines.append(f"| {name} | {e['total']:.1f} MiB | {g['total']:.1f} MiB | {delta(e['total'], g['total'])} |")
            lines += focus_count(chat)
            if "graphics" not in measurements:
                lines += graphics_table(chat)
        if graphics := measurements.get("graphics"):
            lines += ["", "以下拆分另跑同一构建，不与上表合并。"]
            lines += focus_count(graphics)
            lines += graphics_table(graphics)
        lines += window_timings(pilot)
    return lines


def focus_count(chat):
    if not all("window" in r for r in chat):
        return []
    counts = []
    for app in CLIENTS:
        windows = [r["window"] for r in chat if r["client"] == app]
        focused = sum(w["active"] and w["visible"] for w in windows)
        counts.append(f"{app} {focused}/{len(windows)}")
    return ["", "120 轮会话在内存采样时同时有焦点且可见的次数为 " + "，".join(counts) +
            "。每次在读取进程前检查一次，未连续监控窗口。"]


def visible_trials(traces):
    for row in traces:
        for phase, n in (("idle", 60), ("up", 90), ("down", 90), ("typing", 90)):
            assert len(row["intervals"][phase]) == n and phase in row["windows"]
    return set.intersection(*[
        {row["trial"] for row in traces if row["client"] == app and
         all(w["active"] and w["visible"] for w in row["windows"].values())}
        for app in CLIENTS
    ])


def frame_intervals(rows):
    vals = [median(p95(r["intervals"][k]) for r in rows) for k in ("idle", "up", "down", "typing")]
    moves = [ms for r in rows for k in ("up", "down") for ms in r["intervals"][k]]
    return vals, sum(ms > 33 for ms in moves), len(moves), max(moves)


def window_timings(result):
    data = result["measurements"]
    lines = []
    if "work" in data:
        work = data["work"]
        lines += [
            "", f"独立测试采用 {work['period']} ms 的目标操作间隔，间隔过长时不追赶。"
            "90 步上滚、90 步下滚，每步 86 px，随后连续输入 90 个中英文字符。校验每步草稿长度、往返滚动和最终草稿。"
            "GPUI 生成一帧绘制指令，通过进程管道回读状态。Electron 强制读取布局，通过 CDP 取得结果。均包含驱动开销。",
            "",
            "| 客户端 | 启动到看板 | 打开到会话 | 输入往返 p95 | 滚动 CPU 时间 | 输入 CPU 时间 | 静置 CPU | 客户端报告前台 |",
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
        ]
        diagnostics = []
        for client in CLIENTS:
            rows = [r for r in work["results"] if r["client"] == client]
            if all("inputMs" in r["up"] and "inputMs" in r["down"] for r in rows):
                values = [median(p95(r[direction]["inputMs"]) for r in rows) for direction in ("up", "down")]
                diagnostics.append(f"{client} 上滚 {values[0]:.2f} ms、下滚 {values[1]:.2f} ms")
            ready, opened = [median(r[k] for r in rows) for k in ("boardMs", "openMs")]
            p = median(p95(r["typing"]["inputMs"]) for r in rows)
            cost = median(r["up"]["clientMs"] + r["down"]["clientMs"] for r in rows)
            edit = median(r["typing"]["clientMs"] for r in rows)
            idle = median(r["idle"]["clientPct"] for r in rows)
            visible = sum(all(r[k]["visible"] and r[k]["active"] for k in ("window", "endWindow")) for r in rows)
            lines.append(f"| {client} | {ready:.0f} ms | {opened:.0f} ms | {p:.2f} ms | {cost:g} ms | "
                         f"{edit:g} ms | {idle:.2f}% | {visible} / {len(rows)} |")
        if diagnostics:
            lines += ["", "滚动指令往返 p95　" + "，".join(diagnostics) + "。这些数值不含屏幕显示时间。"]
        lines += ["", f"表中为各轮中位数，启动前已启动 Core。GPUI 检查连接和已载入的会话状态，Electron 等看板链接与末条消息出现。"
                  f"静置时间为 {work['pause']/1000:g} 秒。CPU 取客户端进程累计时间之差，100% 等于占用一个逻辑核，未计入 Core。"
                  "Electron 检查页面焦点与可见性，GPUI 检查系统窗口是否活跃、可见。"
                  "两端任一未全程处于前台时，CPU 和耗时只作为各自的诊断数据。"
                  "启动读数包含测试驱动、不同加载判据及缓存影响，不能当作实际冷启动计时。"]
    if "paceFailure" in result:
        lines += ["", "**未测得本版的前台帧间隔。** 独立窗口回调测试等待 12 秒后超时，"
                  "当时 GPUI 窗口报告不可见。完全遮挡时 macOS 的显示回调可能暂停。未用手动刷新或旧版样本填补。"]
    if "pace" in data:
        lines += ["", "每次收到窗口回调后滚动 86 px，或输入一字。两端分别用系统窗口回调和 requestAnimationFrame 计时。"
                  "只对照双方在静止、上滚、下滚、输入四段回调中都保持焦点且可见的配对轮次。"
                  "间隔单位 ms，先求每轮 p95，再取轮间中位数。", ""]
        traces = data["pace"]["results"]
        paired = visible_trials(traces)
        n = len({row["trial"] for row in traces})
        lines += [f"前台配对 {len(paired)} / {n} 轮。超过 33 ms 的比例合并计算上滚与下滚，只统计回调间隔。"]
        if paired:
            lines += ["", "| 客户端 | 静止 | 上滚 | 下滚 | 输入 | 滚动超过 33 ms | 最长滚动间隔 |",
                      "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
            for client in CLIENTS:
                rows = [r for r in traces if r["client"] == client and r["trial"] in paired]
                assert len(rows) == len(paired)
                vals, slow, count, longest = frame_intervals(rows)
                lines.append(f"| {client} | " + " | ".join(f"{v:.2f}" for v in vals)
                             + f" | {slow}/{count}（{slow/count:.2%}） | {longest:.2f} |")
            lines += ["", "帧回调包含应用调度时延，无法直接获得屏幕呈现时间或物理按键到像素的延迟。"
                      "输入使用程序逐字提交文本，系统拼音候选窗口另见界面报告。"]
    return lines

MOTION = [
    ("open", "打开", 0, 459), ("expand", "展开", 459, 1161),
    ("collapse", "收起", 1161, 459), ("close", "关闭", 459, 0),
]


def motion_run(folder):
    out = {}
    for which in ("first", "repeat"):
        data = json.loads((folder / f"motion-{which}.json").read_text())
        for name, _, start, stop in MOTION:
            sample = data[name]
            points = sample["trace"]
            assert points[0] == [0, start] and points[-1][1] == stop, (folder, name, points)
            assert all(a[0] < b[0] and a[1] != b[1] and 0 <= b[1] <= 1161
                       for a, b in zip(points, points[1:]))
            sample["changes"] = len(points) - 1
            sample["firstMs"] = points[1][0]
            sample["reachedMs"] = next(t for t, width in points if abs(width - stop) <= abs(stop - start) * .05)
            sample["longestMs"] = max((b[0] - a[0] for a, b in zip(points[1:], points[2:])), default=None)
        out[which] = data
    return out


def motion_ab(folders):
    out = []
    for root in folders:
        before = hashes(root)
        size = viewport(root)
        rows = []
        for n in range(1, 4):
            folder = root / "motion" / f"GPUI-{n}"
            log = (folder / "run.log").read_text().splitlines()
            check_window(log, "GPUI", size)
            assert hashes(folder) == before and log[-1] == "PASS"
            rows.append(motion_run(folder))
        out.append(dict(sha256=before, runs=rows))
    assert out[0]["sha256"]["cala-core"] == out[1]["sha256"]["cala-core"]
    return out


def motion_table(data):
    lines = [
        "", "### 会话滑动和宽度变化", "",
        "每轮从看板点开同一个真实会话，展开、收起、关闭，再重复一次。"
        "从发出点击开始，在窗口高度 605 px 处每隔约 3 ms 读取 1,161 个像素，共 900 ms。"
        "这个高度没有文字，统计红、绿通道均为 251 的面板像素。"
        "每次核对起止宽度，依次为 0、459、1,161、459、0 px。",
        "", "下表取各轮中位数。首变指点击到首次读到宽度变化，95% 指首次走完 95% 的距离。"
        "最长间隔只统计首次和末次可见变化之间。一次读屏只反映这条水平线，不能换算成整窗 FPS。",
        "", "| 操作 | 客户端 | 首变 | 95% | 宽度变化次数 | 最长间隔 |",
        "| --- | --- | ---: | ---: | ---: | ---: |",
    ]
    samples = []
    for which, label in (("first", "首次"), ("repeat", "再次")):
        for name, action, _, _ in MOTION:
            for app in CLIENTS:
                runs = [r["motion"][which][name] for r in data[app]]
                samples.extend(runs)
                first, progress, changes = [median(r[k] for r in runs) for k in ("firstMs", "reachedMs", "changes")]
                gap = ("—" if any(r["longestMs"] is None for r in runs)
                       else f"{median(r['longestMs'] for r in runs):.1f} ms")
                lines.append(f"| {label}{action} | {app} | {first:.1f} ms | {progress:.1f} ms | {changes:g} | {gap} |")
    lines += ["", f"本轮实测两次读屏之间最长为 {max(v['maxGap'] for v in samples):.1f} ms，已包含调度开销。"
              "各轮原始时间和宽度见完整采样中的 motion。"]
    return lines


def motion_diagnostic(versions):
    lines = ["", "### 首次打开时的停顿", "",
             "在同一台 Linux 虚拟机另做三轮诊断。第一版用 GPUI 矢量路径画输入框旁的上下文圆环，"
             "另一版改用和桌面端相同的 SVG 圆环，复用图标绘制和缓存。"
             "比较首次和再次打开期间，面板宽度连续两次变化之间的最长间隔。",
             "", "| 圆环绘制方式 | 首次打开三轮 | 首次中位数 | 再次中位数 |",
             "| --- | --- | ---: | ---: |"]
    for name, version in zip(("矢量路径", "SVG 图标"), versions):
        first, repeat = [[r[k]["open"]["longestMs"] for r in version["runs"]] for k in ("first", "repeat")]
        values = "、".join(f"{v:.1f}" for v in first)
        lines.append(f"| {name} | {values} ms | {median(first):.1f} ms | {median(repeat):.1f} ms |")
    return lines + ["", "**原因推断**　另行跟踪时主线程出现 112 ms 等待，CPU 采样在停顿区间命中 LLVM 编译。"
                    "换用图标后首开停顿缩短，符合软件渲染首次编译路径的开销。两版可执行文件的调试符号处理不同。"
                    "诊断时后台另有测试，未把这里的读数并入正式对照，也不能据此预测实体显卡表现。"]


def linux_runs(root):
    """Keep only the matched foreground runs, without private paths or PID lists."""
    result = {"host": (root / "host.txt").read_text().splitlines(), "sha256": hashes(root), "viewport": viewport(root)}
    for app in CLIENTS:
        n = len(list((root / "pixel").glob(f"{app}-*")))
        if n < 3 or n != len(list((root / "stream").glob(f"{app}-*"))):
            raise RuntimeError(f"Need at least three complete pairs for {app}")
        rows = result[app] = []
        for i in range(1, n + 1):
            sample = {}
            for mode in ("pixel", "stream", "motion"):
                folder = root / mode / f"{app}-{i}"
                log = (folder / "run.log").read_text().splitlines()
                check_window(log, app, result["viewport"])
                if hashes(folder) != result["sha256"] or log[-1] != "PASS":
                    raise RuntimeError(f"Invalid measurement: {folder}")
                if mode == "motion":
                    sample[mode] = motion_run(folder)
                elif mode == "stream":
                    path = next(folder.glob("*-stream.json"))
                    sample[mode] = r = json.loads(path.read_text())
                    assert len(r["ms"]) == 72 and r["p95"] == p95(r["ms"])
                    assert r["resume"] == r["ms"][36]
                    r["steadyP95"] = p95(r["ms"][18:36] + r["ms"][54:])
                else:
                    for action, count in [("idle", 0), ("scroll", 30), ("type", 54), ("rise", None), ("fall", None)]:
                        sample[action] = r = json.loads((folder / f"x11-{action}.json").read_text())
                        if count is None:
                            inputs, updates = r["trace"]["inputs"], r["trace"]["changes"]
                            assert len(inputs) == 120 and len(updates) >= 2
                            assert inputs == sorted(inputs) and updates[-1] > inputs[-1] - 200
                            assert r["samples"] == [b-a for a, b in zip(updates, updates[1:])]
                            assert min(r["samples"]) > 0
                        else:
                            assert len(r["samples"]) == count
                        if r["samples"]:
                            assert r["p95"] == p95(r["samples"])
                        for key in ("before", "after"):
                            item = r[key]
                            item["processes"] = len(item.pop("ticksByPid"))
                            item.pop("coreTicks")
            rows.append(sample)
    assert len(result["GPUI"]) == len(result["Electron"])
    return result


def sustained_table(data):
    lines = [
        "### 持续滚动的可见变化", "",
        "每轮上滚、下滚各连续发送 120 次，目标每秒 60 次。独立轮询 352 × 192 的消息正文，"
        "相对上次有效读数至少有 500 个像素的绿色通道变化大于 32 时计一次。"
        "记录首末可见变化之间的相邻间隔，末次输入后继续采 450 ms。"
        "将 60 Hz 滚动的目标作为读屏参考线，p95 不超过 20 ms，长于 33 ms 的间隔占比低于 1%。", "",
        "| 方向 | 客户端 | 观察间隔数 | p50 | p95 | 超过 33 ms | 最长间隔 | 对照参考线 |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    traces = []
    for mode, label in (("rise", "上滚"), ("fall", "下滚")):
        for app in CLIENTS:
            batch = [r[mode] for r in data[app]]
            intervals = [v for r in batch for v in r['samples']]
            traces.extend(r['trace'] for r in batch)
            slow = sum(v > 33 for v in intervals) / len(intervals)
            tail = median(r["p95"] for r in batch)
            verdict = "范围内" if tail <= 20 and slow < .01 else "超出"
            lines.append(f"| {label} | {app} | {len(intervals)} | {median(r['p50'] for r in batch):.1f} ms | "
                         f"{tail:.1f} ms | {slow:.2%} | {max(intervals):.1f} ms | {verdict} |")
    hz = [119000 / (r["inputs"][-1] - r["inputs"][0]) for r in traces]
    lines += ["", f"轮内输入频率为 {min(hz):.1f}–{max(hz):.1f} Hz。最长读屏间隔 {max(r['maxReadGap'] for r in traces):.1f} ms。"
              "分位数列为各轮分位数的中位数，其余列汇总所有轮次。读屏会消耗 CPU，可能漏掉短促或画面相同的帧。"
              "这项数据用于比较虚拟桌面上可见更新的稳定性，不能据此判断实体 GPU 能否达到 60 fps。", ""]
    return lines


def linux_table(data):
    n = len(data["GPUI"])
    host = data["host"]
    lines = [
        "", "## Linux 前台窗口实测", "",
        f"{host[1].split('=', 1)[-1].strip(chr(34))} {host[2]}，{host[3]} 个虚拟 CPU，"
        f"Electron {host[4]}，Openbox 与 Xvfb，Mesa 软件渲染。"
        f"两端各 {n} 轮，交替先后顺序。这里使用正式客户端程序，独立 Core，"
        f"两端内容区均为 1440 × 868，Electron 菜单实测 {data['viewport']['menu']} 像素。"
        "每次输入均检查前台窗口。结果仅代表这个虚拟机环境。", "",
        "### 从按键或滚轮事件到可见变化", "",
        "打开 120 轮会话。通过 XTest 发送事件，用 XGetImage 间隔约 2 ms 读取目标区域。"
        "计时截止第一次读到变化，包含抓取开销。滚动每轮 30 次，向上向下各 15 次，间隔 400 ms。"
        "输入每轮 54 次，打字、退格、再打字各 18 次，间隔 140 ms。"
        "忽略光标闪烁，最后检查 Core 只收到一条内容正确的消息。", "",
        "| 操作 | 客户端 | p50 中位数 | p95 中位数 | 各轮 p95 范围 | 最慢一次 |",
        "| --- | --- | ---: | ---: | ---: | ---: |",
    ]
    for mode, label in [("type", "输入"), ("scroll", "滚动")]:
        for app in CLIENTS:
            samples = [r[mode] for r in data[app]]
            values = [r["p95"] for r in samples]
            lines.append(f"| {label} | {app} | {median(r['p50'] for r in samples):.1f} ms | "
                         f"{median(values):.1f} ms | {min(values):.1f}–{max(values):.1f} ms | "
                         f"{max(r['max'] for r in samples):.1f} ms |")
    lines += [
        "", "p50 和 p95 均按最近秩计算后取跨轮中位数。两端单次滚轮位移与惯性可能不同。"
        "只测首个画面变化，未测滚动结束、显示器扫描或持续帧率。", "",
        *sustained_table(data),
        *motion_table(data),
        "### 处理器与内存", "",
        "CPU 为同一客户端进程树累计 CPU 时间除以墙钟时间，100% 表示用满一核。"
        "仅在进程集合稳定时汇报。PSS 按比例分摊共享页，在每项开始前采样，含一次 Core。"
        "两列均为各轮中位数。macOS 使用不同的内存统计方式，两组数据应分别解读。", "",
        "| 操作 | 客户端 | 客户端 CPU | Core CPU | 客户端 PSS | 含 Core 的 PSS |",
        "| --- | --- | ---: | ---: | ---: | ---: |",
    ]
    for mode, label in [("idle", "静置 15 秒"), ("scroll", "单步滚动"), ("rise", "连续上滚"), ("fall", "连续下滚"), ("type", "输入")]:
        for app in CLIENTS:
            batch = [r[mode] for r in data[app]]
            cpu = (f"{median(r['clientMs'] / r['elapsedMs'] for r in batch):.1%}"
                   if all(r["stable"] for r in batch) else "进程变化")
            core = median(r["coreMs"] / r["elapsedMs"] for r in batch)
            pss = [r["before"] for r in batch]
            if all(r["clientPssKiB"] and r["corePssKiB"] for r in pss):
                client = f"{median(r['clientPssKiB'] for r in pss) / 1024:.1f} MiB"
                total = f"{median(r['clientPssKiB'] + r['corePssKiB'] for r in pss) / 1024:.1f} MiB"
            else:
                client = total = "未完整读取"
            lines.append(f"| {label} | {app} | {cpu} | {core:.1%} | {client} | {total} |")
    lines += [
        "", "### 流式内容到达时间", "",
        "另开会话，使用上面相同的 72 段测试和 HTTP 计时。下表各轮取中位数，单位 ms。"
        "为了分开观察起步与连续输出，另列两段输出各自后半程的 p95，合计第 19–36、55–72 段。", "",
        "| 客户端 | 第 1 段 | 第 2 段 | 全程 p50 | 全程 p95 | 暂停后首段 | 两段后半程 p95 |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for app in CLIENTS:
        runs = [r["stream"] for r in data[app]]
        vals = [median(r["ms"][i] for r in runs) for i in (0, 1)] + [
            median(r[k] for r in runs) for k in ("p50", "p95", "resume", "steadyP95")
        ]
        lines.append(f"| {app} | " + " | ".join(f"{x:g}" for x in vals) + " |")
    lines += [
        "", "计时精度为毫秒。若第一段恰好赶上已发出的请求，记录可能为 0 ms。第二段有助于判断后续等待。",
        "", "**原因推断**　Electron 的会话在空闲时按 1,500 ms 轮询，活跃时可降至 120 ms。"
        "GPUI 对可见会话发送后安排下一次增量读取。若首批事件等待一次较长的轮询周期，"
        "全程 p95 会明显增大。时序差异不能解释为 GPU 绘制速度差异。"
    ]
    return lines


AGENT_PHASES = {
    "baseline": "空闲 Core，无会话", "oneActive": "1 个正在等回复",
    "oneIdle": "1 个已完成，3 秒", "sixActive": "6 个正在等回复",
    "sixIdle3": "6 个已完成，3 秒", "sixIdle60": "6 个已完成，1 分钟",
    "sixIdle300": "6 个已完成，5 分钟", "retired": "会话进程回收后",
    "resumed": "6 个续聊，等待回复"
}


def check_agent_samples(data):
    points = data["samples"]
    limit = data["idleSeconds"]
    assert data["preserved"] == data["replaced"] == 6
    assert data["releaseSeconds"] <= limit + 30
    assert all(x["core"] > 0 and (x["agents"] > 0) == (x["sessions"] > 0) for x in points)
    assert [x["phase"] for x in points] == [name for name in AGENT_PHASES if
            not name.startswith("sixIdle") or int(name[7:]) + 3 < limit]


def live_group(result):
    """Each stack contains only values from the same process snapshot."""
    data = result["withDesktops"]
    trials = data["trials"]
    identity = result["runtime"]["sha256"]
    assert identity["package"] == result["packages"]["mac"]["sha256"]["cala-desktop"]
    assert identity["cala-core"] == result["sha256"]["cala-core"]
    assert len(data["runs"]) == 2 * trials
    stages = {}
    labels = dict(AGENT_PHASES, baseline="启动到看板")
    for run in data["runs"]:
        assert run["sha256"] == identity and run["idleSeconds"] == data["idleSeconds"]
        check_agent_samples(run)
        seen = 0
        for s in run["samples"]:
            assert s["desktop"] > 0 and s["desktopProcesses"] >= (3 if run["desktop"] == "Electron" else 1)
            assert s["snapshots"] >= seen
            if s["phase"] in ("oneActive", "sixActive", "resumed"):
                assert s["snapshots"] > seen
            seen = s["snapshots"]
            row = dict(app=run["desktop"], trial=run["trial"], bytes=[s[k] for k in ("desktop", "core", "agents")])
            stages.setdefault(s["phase"], []).append(row)
    expected = {(client, i + 1) for client in CLIENTS for i in range(trials)}
    for rows in stages.values():
        assert {(s["app"], s["trial"]) for s in rows} == expected
    return dict(name="withDesktops", label="看板与后台 Codex", roles=["桌面端", "Core", "Codex 进程树"],
                stages=[dict(name=k, label=labels[k], rows=v) for k,v in stages.items()])


def live_table(result):
    data = result["withDesktops"]
    stages = next(g for g in result["samplesByRole"] if g["name"] == "withDesktops")["stages"]
    summary, details = {}, []
    for stage in stages:
        totals = []
        for app in CLIENTS:
            rows = [row["bytes"] for row in stage["rows"] if row["app"] == app]
            totals.append(median(sum(row) for row in rows) / MIB)
        a, b = totals
        summary[stage["name"]] = (a,b)
        details.append(f"| {stage['label']} | {a:.1f} | {b:.1f} | {a-b:.1f} | {delta(a,b)} |")
    a, b = summary["sixActive"]
    releases = [r["releaseSeconds"] for r in data["runs"]]
    version = {r["client"] for r in data["runs"]}
    assert len(version) == 1
    return ["", "## 同时运行桌面端、Core 和 Codex", "",
            f"**6 个会话同时等待回复时，合计由 {a:.1f} 变为 {b:.1f} MiB，减少 {delta(a,b)}。** "
            "这里直接测量各自在运行的桌面端、Core 与这些会话的进程树，逐次相加后取中位数。",
            "", "| 时点 | Electron 合计 | GPUI 合计 | 减少 MiB | 减少比例 |",
            "| --- | ---: | ---: | ---: | ---: |", *details, "",
            f"两端各启动 {data['trials']} 次，在各自全新的临时工作区运行 {next(iter(version))}。"
            "桌面停在看板，直接启动打包的 GPUI 和仓库的 Electron，不连接界面驱动。"
            "工作区使用单独的发布版 Core，测试端点仅在本机提供短回复。"
            f"每次等全部请求到齐后持续 {data['activeSeconds']} 秒，确认其间至少有一次看板快照请求成功，再读内存。",
            "", f"会话结束后等待回收。阈值 {data['idleSeconds']} 秒，"
            f"实测 {min(releases):.2f}–{max(releases):.2f} 秒。"
            "每次续聊都核对了 6 个原会话标识与 6 个新进程。"
            "下拉选择「看板与后台 Codex」可查各轮分项。"
            "不含测试进程和本机协议端点。真实推理、长上下文和工具进程会改变结果。"]


def agents_table(data):
    check_agent_samples(data)
    names = AGENT_PHASES
    points, limit = data["samples"], data["idleSeconds"]
    one, six = [next(p["agents"] for p in points if p["phase"] == key) / MIB
                for key in ("oneIdle", "sixIdle3")]
    lines = ["", "## 后台会话还占多少", "",
             f"单独启动发布版 Core，回复结束 3 秒后，1 个会话的 Codex 进程树占 {one:.1f} MiB，"
             f"6 个合计 {six:.1f} MiB。两版桌面都可以连到同一个 Core，换渲染框架无法消除这部分常驻开销。", "",
             "| 单次取样 | Core | 会话进程树 | 合计 MiB |", "|---|---:|---:|---:|"]
    for row in points:
        a, b = row["core"]/MIB, row["agents"]/MIB
        lines.append(f"| {names[row['phase']]} | {a:.1f} | {b:.1f} | {a+b:.1f} |")
    lines += ["", f"空闲阈值 {limit} 秒。6 个会话全部结束、没有后台子任务，"
              f"最后一个完成后约 {data['releaseSeconds']:.2f} 秒，6 棵进程树均已释放。"
              "续聊时进程全部更换，6 个原生会话 ID 全部保留。", "",
              f"独立的单轮实测，运行本机 {data['client']} 和仓库的回环 Responses 测试端点。"
              "使用空的临时配置，仅返回短文本，无外部推理。通过 Core 的会话进程接口枚举 PID，"
              "用 macOS 的 proc_pid_rusage 读取物理占用。未计桌面窗口、测试端点和会话树以外的短命进程。"
              "实际项目的上下文、工具和后台任务会改变占用与回收条件。"]
    return lines


def acceptance_table(result):
    data = result["measurements"]
    memory = result.get("followup", result)
    # Keep the common workload gate separate from the additional 1,000-topic board.
    scores = [(memory["summary"][f"{test}/{phase}"]["savingPct"], title, label)
              for test, (title, phases) in PHASES.items()
              if test != "board" and test in memory["measurements"] for phase, label in phases]
    passed = sum(p >= 40 for p, *_ in scores)
    low, title, stage = min(scores)
    drift = max(run["max"] for run in data["paging"]["runs"])
    condition = " · 检测到锁屏" if memory.get("screenLocked") else ""
    lines = [
        "## 验收速览", "",
        "按任务开始时的 Electron 对照。前台与锁屏分开判定，千条看板单列观察。", "",
        "| 项目 | 目标 | 读数 | 结论 |",
        "| --- | --- | --- | --- |",
        f"| 含 Core 内存中位数{condition} | 每项节省 ≥40% | {passed}/{len(scores)} 项，最低 {low:.1f}%（{title} · {stage}） | "
        f"{'通过' if passed == len(scores) else '有未通过项'} |",
    ]
    if result["headline"]["label"] == "独立前台复测":
        visible = result["headline"]["savingPct"]
        lines.insert(-1, f"| 120 轮会话含 Core · 早期前台复测 | 节省 ≥40% | 打开会话节省 {visible:.1f}% | "
                         f"{'通过' if visible >= 40 else '未通过'} |")
    capacity = data["capacity"]
    if long := capacity_readings(capacity).get(10000):
        growth = max(t["change"] for t in long["GPUI"].values())
        lines.append(f"| {long['count']:,} 事件，开关 {capacity['cycles']} 次 | 关闭 {capacity['settle']/1000:g} 秒后客户端较预热增加 ≤50 MiB | "
                     f"最差一轮 {growth:+.1f} MiB | {'通过' if growth <= 50 else '未通过'} |")
    lines.append(f"| GPUI 会话补页 | 正文偏移 ≤2 px | 最大 {drift:g} px | {'通过' if drift <= 2 else '未通过'} |")
    for cohort, name in ((data, "主测"), (result.get("foreground", {}).get("measurements", {}), "独立前台复测")):
        if not cohort:
            continue
        traces = cohort.get("pace", {}).get("results", [])
        pairs = visible_trials(traces)
        value, verdict = "无双方均可见且活跃的配对轮次", "未验证"
        if pairs:
            rows = [r for r in traces if r["trial"] in pairs and r["client"] == "GPUI"]
            (_, up, down, _), slow, total, _ = frame_intervals(rows)
            value = f"上滚 {up:.2f}、下滚 {down:.2f} ms，超时 {slow}/{total}"
            verdict = "通过" if max(up, down) <= 20 and slow/total < .01 else "未通过"
        lines.append(f"| GPUI 前台滚动回调 · {name} | p95 ≤20 ms，超过 33 ms 的比例 <1% | {value} | {verdict} |")
    lines += ["", "窗口回调只反映调度间隔。实际屏幕呈现、系统拼音选词和全天负载仍需单独验证。"
              "独立复测不计入主测。", ""]
    return lines


def retained_measurements(folder, result):
    """The first acceptance archived Core and driver hashes, but no desktop asset manifest."""
    from hashlib import sha256
    original = (folder / "performance-data.json").read_bytes()
    prior = json.loads(original)
    base = json.loads((folder / "ui-data.json").read_text())["base"]
    assert base == result["source"]["commit"][:8]
    assert prior["sha256"]["cala-core"] == result["sha256"]["cala-core"]
    assert prior["host"][1:] == result["host"][1:]
    assert aggregate(prior["measurements"]) == prior["summary"]
    return dict(base=base, archiveDigest=sha256(original).hexdigest(),
                **{key: prior[key] for key in ("host", "sha256", "measurements", "summary", "linux")})


def retained_tables(prior):
    # Keep the earlier, broader tests out of both the headline and all current thresholds.
    old = prior["measurements"]
    entries = [(k, label) for k, (label, _) in PHASES.items() if k != "chat"]
    lines = ["", "## 早期构建的专项实测", "",
             f"参照标记 `{prior['base']}`，Mac 采集程序 `{prior['sha256']['capture'][:12]}`。"
             "已核对当时的主机、Electron 版本和 Core 指纹。旧批次没有记录完整的页面资源指纹和锁屏状态。"
             "这些结果只作历史参考，不计入本版通过数。", "",
             "每类选取含 Core 的 GPUI 内存最高的步骤，列出同一步骤的两端中位数。单位 MiB。全部步骤见数据文件 incremental.summary。", "",
             "| 场景 | 步骤 | Electron | GPUI | 降幅 |", "| --- | --- | ---: | ---: | ---: |"]
    for key, label in entries:
        rows = [(prior["summary"][f"{key}/{stage}"], name) for stage, name in PHASES[key][1]]
        entry, name = max(rows, key=lambda r: r[0]["GPUI"]["total"])
        lines.append(f"| {label} | {name} | {entry['Electron']['total']:.1f} | {entry['GPUI']['total']:.1f} | {entry['savingPct']:.1f}% |")
    size = old["capacity"]
    group = capacity_readings(size)[10000]
    lines += ["", f"早期万事件会话各测 {size['trials']} 轮，每轮开关 {size['cycles']} 次。"
              f"关闭 {size['settle']/1000:g} 秒后，GPUI 相对预热的客户端占用最大增量为 "
              f"{max(t['change'] for t in group['GPUI'].values()):+.1f} MiB。"]
    for section in [logs(old), stream(old), linux_table(prior["linux"])]:
        lines.extend(line.replace("## ", "## 早期构建 · ", 1) if line.startswith("## ") else line
                     for line in section)
    return lines


def report(result):
    data, summary = result["measurements"], result["summary"]
    session = result["headline"]
    a, b = [session[k] for k in CLIENTS]
    gpu = [s["gpu"] for s in data["chat"] if s.get("gpu")]
    assert len(gpu) == summary["chat/session"]["Electron"]["n"]
    accelerated = all(g[k] == "enabled" for g in gpu for k in ("gpu_compositing", "rasterization"))
    chart_batch = "最近一次增量复测" if "followup" in result else "主测"
    lines = [
        "# Cala 桌面端 · 性能对比",
        "",
        "[完整采样](performance-data.json)　·　[界面对照](compare.html#long)　·　[验证说明](README.md)",
        "",
        f"**{session['label']} · 打开 120 轮会话，含 Core 的内存中位数从 {a['total']:.0f} MiB 降至 {b['total']:.0f} MiB，"
        f"少 {a['total']-b['total']:.0f} MiB（{session['savingPct']:.1f}%）。** "
        f"Electron 范围 {a['low']:.1f}–{a['high']:.1f}，GPUI 范围 {b['low']:.1f}–{b['high']:.1f} MiB。"
        "结论限于本机以下负载，不能外推到所有会话或多设备全天运行。"
        + (f"前台复测来自较早的 GPUI 构建，Electron 和 Core 相同。下图其余各行来自{chart_batch}。" if session["label"] == "独立前台复测" else ""),
        "",
        "![两端内存对照](memory.svg)",
        "",
        f"参照提交 `{result['source']['commit'][:8]}`，Electron {result['source']['version']}。"
        "桌面页面、运行库和 Core 指纹见[采样记录](performance-data.json)中的 `source`，与 Mac 界面报告逐项核对。",
        "",
        *acceptance_table(result),
        "## 内存实测",
        "",
        f"同一台 {result['host'][4].split(': ')[-1]}，{int(result['host'][5].split(': ')[-1])//2**30} GiB，"
        f"macOS {result['host'][2].split()[-1]}，Electron {result['host'][-1]}，GPUI 0.3，Rust 发布构建。"
        f"120 轮会话两端各测 {summary['chat/session']['Electron']['n']} 次，轮换先后顺序，按每次客户端与 Core 之和取中位数，单位 MiB。"
        + ("Electron 各轮均报告 GPU 合成、GPU 栅格化已启用。" if accelerated else "GPU 状态有变动，详见原始数据。"),
    ]
    if followup := result.get("followup"):
        rounds = followup["summary"]["chat/session"]["GPUI"]["n"]
        locked = "检测到锁屏，不能外推前台表现。" if followup.get("screenLocked") else "下方列出采样时的窗口状态。"
        workloads = "120 轮会话、千条看板和终端" if "terminal" in followup["measurements"] else "120 轮会话和千条看板"
        lines += ["", "### 增量内存复测", "",
                  f"本次复测 {workloads}。采集程序 `{followup['sha256']['capture'][:12]}` 使用与发布版相同的 GPUI 客户端代码。"
                  f"每端各 {rounds} 轮，交替启动，统计客户端加 Core 的内存中位数，单位 MiB。{locked}"
                  "前台样本单独列出。补页和万事件会话沿用上次测量。"]
        lines += focus_count(followup["measurements"]["chat"])
        lines += tables(followup["summary"])
    if "incremental" in result:
        lines += ["", "### 首轮增量与专项采样", "",
                  f"采集程序 `{result['sha256']['capture'][:12]}`。此前复查 120 轮会话、向前补页和万事件会话反复开关。"
                  "内存采样期间后台同时转换报告截图，截图工具的进程不计入客户端。其他负载沿用早期专项实测。"]
    if locks := result.get("screenLocked"):
        during = ("主会话对照" if "chat" in locks else "部分项目")
        lines += ["", f"**测试条件**　Mac 在{during}中检测到锁屏。"
                  "每项运行前后各检查一次，检测到锁屏的时点见原始数据中的 screenLocked。"
                  "后台窗口的绘制和内存回收可能与使用中不同，不能据此比较前台流畅度或能耗。"]
    lines += focus_count(data["chat"])
    lines += graphics_table(data["chat"])
    latest_summary = {**summary, **result.get("followup", {}).get("summary", {})}
    lines += processes(data, latest_summary, result["samplesByRole"])
    if "withDesktops" in result:
        lines += live_table(result)
    if "packages" in result:
        lines += packages_table(result["packages"])
    if "runtime" in result:
        lines += runtime_table(result)
    lines += capacity_table(data["capacity"])
    if "history" in data:
        lines += history_table(data["history"])
    if "followup" in result:
        lines += ["", "## 历次专项内存", "",
                  "下表保留早期构建的分项结果。与增量复测重叠的场景请以文首的新数据为准。"]
    lines += tables(summary)
    if "icons" in result:
        lines += ["", "### 单独复测 · 小图标的内存开销", "",
                  "Mac 上另外两份 GPUI 发布构建只改了彩色矢量图标的渲染尺寸。先测旧版再测新版，各启动 3 次，"
                  "这里单看客户端的 phys_footprint 中位数，单位 MiB。与其他批次分开计算。", "",
                  "| 步骤 | 优化前 | 优化后 | 减少 |", "|---|---:|---:|---:|"]
        for phase, label in PHASES["preferences"][1]:
            before, after = [median(s["current"] for s in result["icons"][version]["samples"]
                                    if s["phase"] == phase) / MIB for version in ("before", "after")]
            lines.append(f"| {label} | {before:.1f} | {after:.1f} | {before-after:.1f} |")
        lines += ["", "GPUI 先按 SVG 固有尺寸的两倍生成位图，再按控件尺寸显示。约 41 像素宽的小岛原先生成 "
                  "2508 × 2508 位图，单份 RGBA 就有约 24 MiB。现在保留原图和 viewBox，小岛生成 168 × 168，"
                  "Dock 缩略图为 80 × 80，旗帜为 80 × 60。系统 Dock 图标不变。进程读数包含缓存和图形开销，"
                  "不能用单份 RGBA 字节数直接推算。"]
    if "photoAB" in result:
        lines += photo_table(result["photoAB"])
    if "samplingAB" in result:
        lines += sampling_table(result["samplingAB"])
    if "sourceAB" in result:
        lines += source_table(result["sourceAB"])
    if "reopen" in data:
        reopening = data["reopen"]
        lines += ["", "### 连续打开和关闭大图", "",
                  "单独在同一进程内反复进入会话、放大到 200%、退出预览、返回看板。每轮记录关闭后占用，单位 MiB，含 Core。", ""]
        for app in CLIENTS:
            rows = [s for s in reopening if s["client"] == app and s["phase"].startswith("closed")]
            totals = [(r["current"]+r["core"]) / MIB for r in rows]
            if totals:
                change = totals[-1] - totals[0]
                values = " → ".join(f"{s:.1f}" for s in totals)
                lines.append(f"- {app}　{values}。末次与首次相差 {change:+.1f} MiB。")
        lines += ["", "大图预览关闭后仍有进程占用。此测试只能判断观察期内的走势，不能证明长时间运行没有泄漏。"]
    if "logs" in data:
        lines += logs(data)
    if "agents" in result:
        lines += agents_table(result["agents"])
    lines += timing(result)
    lines += paging_table(data["paging"])
    if "scrollbar" in data:
        lines += scrollbar_table(data["scrollbar"])
    if "stream" in data:
        lines += stream(data)
    if "linux" in result:
        lines += linux_table(result["linux"])
    if "motionAB" in result:
        lines += motion_diagnostic(result["motionAB"])
    if "incremental" in result:
        lines += retained_tables(result["incremental"])
    lines += [
        "", "## 怎么解读", "",
        "- **口径**　开关会话连续采样使用 `proc_pid_rusage`，常规场景通过 macOS 的 `footprint` 读取各进程当前 `phys_footprint` 并求和。"
        "Electron 使用 `app.getAppMetrics()` 列出的浏览器、渲染、GPU 与工具进程。GPUI 网页场景还计入同资源组新建的 WebKit 子进程。"
        "Core 单独读取并加一次。进程依次读取，存在采样时间差和共享页归属差异。客户端对比未计入测试程序、终端 shell 及外部 Agent。",
        "- **输入**　同一版本真实 Core、临时数据库与 Git 项目，Agent 由仓库协议测试程序输出固定结果。"
        "120 轮含 120 次命令输出、30 个 Rust 代码块、中英文和表情。普通滚动各方向 75 步，每步 86 px。"
        "内嵌网页为本地两页各 400 项。终端使用实际 PTY，20 张 1,024 × 1,024 Kitty 直传图片。"
        "非浏览器场景不打开网页。首轮截图在最后一次内存读数之后采集。",
        "- **构建**　Electron 加载生产资源，通过 Playwright 驱动。GPUI 采集程序与客户端共用 Rust 视图与入口，"
        "通过独立驱动向窗口派发事件，运行过程中可读取交互状态。安装包启动另测。这里并未测量安装包用户的全天使用情况。",
        "- **推断**　常驻进程变少、会话按页回收、大图使用按行缩略图、终端按显示尺寸保留纹理，均可能贡献节省。"
        "这些测试衡量整个客户端的差异，无法单独归因给 Metal 或某一个优化。共享 Core 和外部 Agent 仍可能占据大量内存。",
        "- **建议**　把常见场景含 Core 中位数节省至少 40% 作为内存门槛。"
        "同时要求前台真实输入与滚动不退步、长会话不跳位、关键流程和视觉验收通过。满足内存门槛不等于可以切换默认客户端。",
    ]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, default=ROOT / ".cala/qa/benchmarks")
    parser.add_argument("--out", type=Path, default=ROOT / "docs/desktop-gpui")
    parser.add_argument("--incremental", type=Path,
                        help="Prior two-report folder. Only chat, capacity and paging are measured again.")
    parser.add_argument("--runtime", type=Path, help="Mac direct-versus-instrumented runtime.json")
    parser.add_argument("--packages", type=Path, help="Root containing delivery/ and qa/packaged-{mac,linux}")
    parser.add_argument("--with-desktops", type=Path, help="Simultaneous Mac desktop, Core and Codex samples")
    parser.add_argument("--agents", type=Path, help="Local Codex process memory and idle release run")
    parser.add_argument("--icons", type=Path, help="Separate before/after GPUI icon recordings")
    parser.add_argument("--mip-ab", type=Path, help="Matched PNG preview sampling experiment")
    parser.add_argument("--photo-ab", type=Path, help="Matched large-allocation experiment")
    parser.add_argument("--source-ab", nargs=2, type=Path, metavar=("BEFORE", "AFTER"),
                        help="GPUI-only source benchmark directories")
    parser.add_argument("--motion-ab", nargs=2, type=Path, metavar=("BEFORE", "AFTER"),
                        help="Before and after X11 motion captures")
    parser.add_argument("--followup", type=Path, help="Paired chat, board and optional terminal memory checks")
    parser.add_argument("--foreground", type=Path, help="Separate visible-window pilot and build hashes")
    parser.add_argument("--linux", type=Path, help="Linux benchmark directory")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    files = {k: FILES[k] for k in ("chat", "capacity", "paging")} if args.incremental else FILES
    result = read(args.input, files)
    if args.incremental:
        result["incremental"] = retained_measurements(args.incremental, result)
    if args.followup:
        keys = ["chat", "board"]
        if (args.followup / "terminal").is_dir():
            keys.append("terminal")
        followup = read(args.followup, {k: FILES[k] for k in keys})
        assert followup["source"] == result["source"] and followup["host"][1:] == result["host"][1:]
        followup["summary"] = aggregate(followup["measurements"])
        assert len({r["GPUI"]["n"] for r in followup["summary"].values()}) == 1, "Unequal follow-up runs"
        result["followup"] = followup
    if args.foreground:
        files = {k: FILES[k] for k in ("pace", "chat", "work")}
        if (args.foreground / "graphics").exists():
            files["graphics"] = "performance.json"
        pilot = read(args.foreground, files)
        assert pilot["source"] == result["source"] and pilot["host"][1:] == result["host"][1:]
        result["foreground"] = pilot
    result["summary"] = aggregate(result["measurements"])
    result["headline"] = headline(result)
    result["samplesByRole"] = phase_samples(result)
    if args.packages:
        result["packages"] = package_runs(args.packages)
    if args.runtime:
        result["runtime"] = json.loads(args.runtime.read_text())
    if args.with_desktops:
        result["withDesktops"] = json.loads(args.with_desktops.read_text())
        result["samplesByRole"].insert(1, live_group(result))
    if args.agents:
        result["agents"] = json.loads(args.agents.read_text())
    if args.icons:
        result["icons"] = json.loads(args.icons.read_text())
    if args.photo_ab:
        result["photoAB"] = photo_runs(args.photo_ab)
    if args.mip_ab:
        result["samplingAB"] = photo_runs(args.mip_ab, expand=True)
    if args.source_ab:
        result["sourceAB"] = source_runs(args.source_ab)
    if args.motion_ab:
        result["motionAB"] = motion_ab(args.motion_ab)
    if args.linux:
        result["linux"] = linux_runs(args.linux)
        result["linux"]["source"] = reference_build(args.linux, result["source"])
    markdown = report(result)
    (args.out / "performance-data.json").write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    (args.out / "performance.md").write_text(markdown)
    chart(result, args.out / "memory.svg")
    print(markdown.splitlines()[4])

