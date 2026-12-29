"""Build an offline pixel comparison from the two completed test runs."""
from concurrent.futures import ThreadPoolExecutor
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

from x11_evidence import reference_build, account_focus, check_window, draft_position, interaction_checks, race_end, terminal_track, viewport
from screen_metrics import (BLOCKED, RENDERERS, SCENES, completed,
                            report_scene, screen_names)
from ui_scenes import FULL, WINDOWS
from bubble_metrics import CROPS as BUBBLE_CROPS, check as bubble_geometry

root = Path(__file__).resolve().parents[2]
default_out = root / "docs/desktop-gpui"


def dist(rows):
    return dict(count=len(rows), passed=sum(x["pass"] for x in rows),
                **{k: round(median(x[k] for x in rows), 2)
                   for k in ("edge", "changed", "mae")})


def statistics(rows):
    return dict(region=dist(rows), whole=dist([r["whole"] for r in rows]))


def scene_link(r):
    return f"[{r['caption']}](compare.html#{r['name']})"


def photo_geometry(assets):
    """Check the high-frequency pattern separately. It still counts in full."""
    from screen_metrics import edges, read_rgb
    import numpy as np

    results = {}
    for app in RENDERERS:
        rgb = read_rgb(assets / f"{app}-photo-expanded.webp", scale=1)
        area = rgb[250:606, 540:1090]
        y, x = np.where((np.ptp(area, axis=2) < 3) & (area.max(2) < 170) & (area.min(2) > 85))
        results[app] = {
            "bounds": [int(x.min()+540), int(y.min()+250), int(x.max()+540), int(y.max()+250)],
            "edges": int(edges(rgb[341:500, 630:920]).sum()),
        }
    return results


TERMINAL_MEDIA = {"term-kitty", "term-delete", "term-sixel", "term-iip", "term-local",
                  "term-scroll-images", "term-old-images", "term-thumbnail", "term-restored"}


def terminal_media(assets):
    """Count color patches independently of the phase of the red/blue GIF."""
    from screen_metrics import read_rgb
    import numpy as np

    results = {}
    for app in RENDERERS:
        def image(scene):
            return read_rgb(assets / f"{app}-term-{scene}.webp", scale=1)

        def patches(scene):
            r, g, b = image(scene)[197:295, 733:772].transpose(2, 0, 1)
            return {"green": int((g - np.maximum(r, b) > 110).sum()),
                    "redOrBlue": int((np.maximum(r, b) - g > 110).sum())}

        rgb = image("restored")[215:244, 740:775]
        luma = rgb.mean(2)
        results[app] = {
            "restored": {"min": round(float(luma.min()), 1), "max": round(float(luma.max()), 1),
                         "std": round(float(luma.std()), 1)},
            "colors": {key: patches(key) for key in ("kitty", "delete", "sixel", "iip",
                                                      "scroll-images", "old-images", "local")},
        }
    return results


def wayland_shots(folder, assets):
    from PIL import Image
    for name, x, y in [("source", 922, 1458), ("web-cut", 1434, 530), ("from-web", 514, 1458)]:
        with Image.open(folder / f"linux-{name}.png") as screen:
            assert screen.size == (2880, 1736)
            screen.crop((x, y, x + 560, y + 130)).save(assets / f"wayland-{name}.png")


WORKFLOWS = [
    ("看板与导航", "board surfaces topic navigation recent archive search", "board-light",
     "项目分组、拖动、搜索定位、归档、标题选择和快捷键"),
    ("创建与竞赛", "creation attachments related race", "race-twenty",
     "附件、长草稿、丢回包重试、分叉、分屏、20 组竞赛与采用"),
    ("会话与审批", "bubble messaging configuration requests history reading", "approval",
     "首条消息、排队、切模型、历史翻页、审批和行内回复"),
    ("富文本与预览", "story visual", "context-meter",
     "上下文用量、文件、图片、图表、代码、跨块选中和复制"),
    ("工具与终端", "tools terminal", "hunks",
     "差异定位、文件编辑、网页、分栏、终端尺寸与重新折行"),
    ("Cala Bot", "bot", "bot-summary",
     "进行中任务、历史定位、文件交付、计划与记忆"),
    ("设备与连接", "host remote devices connection", "settings-4",
     "设备切换、直连、离线、两跳访问和远端写入回执"),
    ("设置与扩展", "setup install-info agents preferences workspace connectors", "settings",
     "初始配置、安装命令、账号、模型、输入法、快捷键、关窗重开、连接器与扩展"),
    ("监控与反馈", "monitor resources statistics radar", "quota",
     "通知、资源用量、统计筛选、反馈来源和问题处理"),
]


def workflows(tests):
    remaining = set(tests)
    rows = []
    for name, suites, scene, actions in WORKFLOWS:
        subset = sorted(k for k in tests if k.partition("/")[0] in suites.split())
        if not subset:
            continue
        assert remaining.issuperset(subset), name
        remaining.difference_update(subset)
        rows.append(dict(name=name, scene=scene, actions=actions, tests=subset,
                         passed=sum(tests[k]["ok"] for k in subset)))
    if remaining:
        raise ValueError(f"Assign interaction suites to workflows: {sorted(remaining)}")
    return rows


def native_crops(folder, assets, boxes):
    from PIL import Image
    checks = {}
    for name, box in boxes.items():
        dest = assets / (name + ".png")
        with Image.open(folder / f"native-{name}.png") as img:
            expected = (2100, 976) if name.startswith("language-") else (2880, 1736)
            assert img.size == expected, (name, img.size)
            img.crop(box).save(dest)
        checks[name] = hashlib.sha256(dest.read_bytes()).hexdigest()
    return checks


def action_checks(logs, tests, refs):
    """Keep numeric results and allowlisted markers only. Raw logs can contain addresses."""
    def passed(test, ref):
        return tests.get(test, {}).get("ok") and refs.get(ref, {}).get("ok")

    def lines(name):
        return (logs / (name + ".log")).read_text().splitlines()

    out = {}
    if passed("preferences/lifecycle", "lifecycle"):
        e = lines("reference-lifecycle")
        assert "PASS draft survives window close and activate" in e
        assert "PASS setup opens from the app menu and closes on window reopen" in e
        assert "Two clean window lifecycles, pending draft, Core binding menu and Setup verified." in lines("preferences-lifecycle")
        out["lifecycle"] = dict(reopens=2, draftLength=4)
    if tests.get("preferences/lifecycle", {}).get("ok") and "Verified exact draft after immediate Cmd-Q and process restart." in lines("preferences-lifecycle"):
        out["draftExit"] = True
    if tests.get("tools/files", {}).get("ok"):
        files = lines("tools-files")
        if "PASS Core readback after immediate window close and direct app termination" in files:
            assert "native terminate 1" in files and "probe afterDiscard" in files
            assert "ok discard:false,tabs:1,diff_scope:all" in files
            out["fileExit"] = True
    if tests.get("host", {}).get("ok") and "Topic draft kept its original non-first project after a device round trip." in lines("host"):
        out["projectReturn"] = True
    if tests.get("creation/draft", {}).get("ok"):
        untouched = [s for s in lines("creation-draft") if s.startswith("ok form:true,busy:false,submit:true,prompt:")]
        if len(untouched) == 2 and untouched[0] == untouched[1]:
            out["modifierDraft"] = int(untouched[0].split(":")[-1])
    if tests.get("tools/scrollback", {}).get("ok"):
        terminal = lines("tools-scrollback")
        if "ok term_selected:143" in terminal:
            for row in ("ok term_selected:966", "ok term_scroll:35,term_selected:966", "ok term_scroll:0,term_selected:3",
                        "ok term_selected:0", "PASS cross-page selections, keyboard pages, full-screen arrows, control keys and SGR mouse reports"):
                assert row in terminal, row
            out["terminalSelection"] = dict(lines=240, fullBytes=966, extendedBytes=143)
    if tests.get("agents/provider", {}).get("ok") and "PASS key placeholder followed the saved API endpoint." in lines("agents-provider"):
        out["apiMask"] = True
    if passed("preferences/access", "keyboardFocus"):
        values = lines("reference-keyboardFocus")
        assert "PASS tab order, switch states, Escape, Enter and Space" in values
        assert any(s.startswith("AXPress, switch values, Tab and Shift-Tab, Enter") and
                   "restoration after dialogs and sessions verified" in s
                   for s in lines("preferences-access"))

        def focused(label):
            result, = [s.removeprefix(label + " ") for s in values if s.startswith(label + " ")]
            assert result in ("true", "false")
            return result == "true"

        marker = "PASS race switch focus after both Space presses"
        out["keyboard"] = dict(switchFocus=marker in values and marker in lines("preferences-access"),
                               axTopic=focused("AX new topic focused"),
                               dialog=focused("Focus after dialog"), task=focused("Focus after session"))

    if passed("preferences/composition", "imeCompose"):
        rounds = next(int(s.split()[-1]) for s in lines("reference-imeCompose")
                      if s.startswith("Electron IME rounds "))
        assert rounds == 100
        assert any(s.startswith(f"PASS {rounds} AppKit marked") and s.endswith("one send")
                   for s in lines("preferences-composition"))
        out["ime"] = dict(rounds=rounds, receiptsPerClient=1)

    if passed("tools/terminal", "termKeys"):
        # Distinguish a successful close *button* from a successful shortcut.
        e = lines("reference-termKeys")
        g = lines("tools-terminal")
        panes = ("term-split", "term-three", "term-zoom", "term-two", "term-one", "closed-term")
        results = [s.split()[-1] for s in e if s.startswith("Closing with button ")]
        assert len(results) == len(set(results)) and set(results) <= set(panes[3:])
        assert [s.split()[2] for s in e if s.startswith("Pane transition ")] == list(panes)
        assert [s for s in g if s.startswith("ok panes:")] == [
            "ok panes:2", "ok panes:3", "ok panes:1", "ok panes:2", "ok panes:1"]
        assert "ok tools:false,tabs:0" in g
        out["panes"] = dict(electronButtonFallback=results, gpuiShortcutCloses=3)

    if passed("terminal", "termImages"):
        for name in ("terminal", "reference-termImages"):
            assert "PASS image protocol and both GIF frames" in lines(name)
        out["termImages"] = dict(electronSamples=32, gpuiSamples=8, framesSeen=2)
        for s in lines("reference-termImages"):
            if s.startswith("Terminal image input "):
                events = json.loads(s.split(" ", 3)[3])
                out["termImages"]["wheel"] = dict(events=len(events), deltaY=sum(y for y, _ in events),
                                                   wheelDeltaY=sum(t for _, t in events))
    if passed("radar/decision", "radarDecision"):
        for name in ("radar-decision", "reference-radarDecision"):
            assert "PASS radar linked one completed task" in lines(name)
        out["radar"] = True
    if passed("bot/paging", "botPages"):
        e = {s.split()[2]: json.loads(s.split(" ", 3)[3]) for s in lines("reference-botPages")
             if s.startswith("Bot paging ")}
        g = lines("bot-paging")
        windows = {s.split()[1]: json.loads(s.split(" ", 2)[2])["botWindow"]
                   for s in g if s.startswith("sample bot-")}
        assert "ok bot_entries:60" in g and "ok bot_entries:68" in g
        assert e["start"]["rows"] == 60 and e["older"]["rows"] == 68
        assert e["older"]["top"] == 0 and windows["bot-archive"][:3] == [68, 0, 0]
        assert e["up"]["rows"] == windows["bot-up"][0] == 68
        window = windows["bot-up"]
        after = dict(electron=e["up"]["first"], native=window[1])
        if window[1] == 0:
            # The first GPUI entry includes its leading space. For later
            # entries the local offset is not comparable to DOM scrollTop.
            after["top"] = [e["up"]["top"], window[2]]
        out["botPages"] = dict(initial=60, total=68, after52=after, after88=0)

    if passed("bot/anchoring", "botAnchoring"):
        e = {s.split()[2]: json.loads(s.split(" ", 3)[3]) for s in lines("reference-botAnchoring")
             if s.startswith("Bot paging ")}
        g = {s.split()[1].removeprefix("bot-"): json.loads(s.split(" ", 2)[2])["botWindow"]
             for s in lines("bot-anchoring") if s.startswith("sample bot-")}
        keys = ("loaded", "next-tick", "reverse-tick")
        assert all(e[key]["rows"] == g[key][0] == 68 for key in keys)
        out["botAnchor"] = dict(
            electron=[e[key]["top"] for key in keys],
            native=[g[key][2] if g[key][1] == 0 else None for key in keys],
            firstNative=[g[key][1] for key in keys],
            electronRowsBefore=e["near"]["rows"], nativeLayoutItemsBefore=g["near"][0],
        )
    if passed("agents/accounts", "acc"):
        e = lines("reference-acc")
        g = lines("agents-accounts")
        assert "ok account:true" in g[g.index("probe removed"):]
        assert ("Account reentry opened" in e) != ("Account reentry unchanged" in e)
        out["account"] = dict(electronOpened="Account reentry opened" in e, gpuiOpened=True)
    if passed("workspace/space", "spaceEdited"):
        e = lines("reference-spaceEdited")
        g = lines("workspace-space")
        for source in [e, g]:
            assert "PASS picked final emoji and restored whale" in source
        metrics = json.loads(next(s.removeprefix("Emoji viewport ") for s in e if s.startswith("Emoji viewport ")))
        pos, end, height = json.loads(next(s.removeprefix("sample end ") for s in g if s.startswith("sample end ")))["emoji"]
        assert metrics["count"] == 2430 and "ok emoji_end:true,emojis:2430" in g
        assert abs(pos-end) < 1
        out["emoji"] = dict(count=metrics["count"], electronHeight=metrics["height"], gpuiHeight=height,
                            electronContent=metrics["scrollHeight"], gpuiContent=end+height)
    if passed("story/chart", "chart"):
        e = lines("reference-chart")
        g = lines("story-chart")
        _, _, _, _, expanded, visible = next(s.split() for s in e if s.startswith("Chart after outside click "))
        assert expanded in ("0", "1") and visible in ("true", "false")
        assert g.count("ok goto:false") == 2 and "web total/visible/ready 1/0/0" in g
        assert "web total/visible/ready 0/0/0" in g
        live = g.count("native surface:34,16 1") == 2
        if live:
            assert g.count("ok goto:true") == 3 and g.count("native surface:size:chat,149 1") == 3
        out["chart"] = dict(electronExpanded=expanded=="1", electronSearch=visible=="true", gpuiExpanded=not live, gpuiSearch=live)
    if passed("tools/web", "webPreview"):
        e = lines("reference-webPreview")
        out["web"] = dict(electronMinus3="Preview client (-3)" in e)
    if passed("story/artwork", "artwork"):
        g = lines("story-artwork")
        if "ok image_right:true" in g:
            assert "ok image_left:true,image_overflow:true" in g
            assert "PASS image right and left" in lines("reference-artwork")
            out["imageEdges"] = dict(wheelAndDrag=g.count("ok image_right:true") == 2
                                     and g.count("ok image_left:true,image_overflow:true") == 2)
    if passed("story/photos", "photo"):
        g = lines("story-photos")
        if "ok photo_corner:true" in g:
            assert "ok photo_origin:true" in g
            assert "PASS photo lower right and origin" in lines("reference-photo")
            out["photoEdges"] = True
    if passed("preferences/languages", "languages"):
        g = lines("preferences-languages")
        assert "ok preference:true,choice_visible:true" in g
        out["languages"] = g.count("ok choice_visible:true") + 1

    if passed("messaging/streaming", "streamReplies"):
        live = lines("messaging-streaming")
        assert "ok turns:2,answer_bytes:288" in live and "ok status:completed,answer_bytes:595" in live
        out["stream"] = dict(pause=36, final=72, bytes=[288, 595])
    if passed("install-info", "installInfo"):
        assert "PASS hover, pin, Escape, Enter, outside, batch, purpose" in lines("install-info")
        assert "PASS plan text, hover, geometry, pin, Escape, Enter, outside, batch, purpose" in lines("reference-installInfo")
        out["batch"] = 2
    if passed("agents/unavailable", "agentUnavailable"):
        for name in ("agents-unavailable", "reference-agentUnavailable"):
            assert "PASS unavailable local Agent focus, filter, cancel and removal" in lines(name)
        out["unavailable"] = True
    if passed("connectors", "connectorActions"):
        out["connectors"] = dict(feishu=True, slack=False)
    if passed("creation/retry", "topicRetry"):
        assert any(s.startswith("One upload, two attempts, one topic.") for s in lines("creation-retry"))
        out["retry"] = dict(uploads=1, attempts=2, topics=1)
    if passed("creation/twenty", "formTwenty"):
        assert any(s.startswith("Interrupted team draft restored") for s in lines("creation-twenty"))
        out["teams"] = 20
    if passed("navigation/clone", "slowClone"):
        assert any(s.startswith("37s clone verified on disk and in Core.") for s in lines("navigation-clone"))
        out["clone"] = dict(delaySeconds=37, projects=1)
    if passed("navigation/projects", "localProject") and tests.get("navigation/dialogs", {}).get("ok"):
        assert any(s.startswith("PASS NSOpenPanel project folder") for s in lines("navigation-dialogs"))
        out["folder"] = True
    return out


def counter_checks(assets):
    """Compare the delivered crops against the same client's own settled states."""
    from screen_metrics import read_rgb, measure

    x, y, right, bottom = SCENES["count-rise"][2]
    results = {}
    for app in RENDERERS:
        def badge(stage):
            return read_rgb(assets / f"{app}-{stage}.webp")[y:bottom, x:right].copy()

        mid, end = badge("count-rise"), badge("git-drag")
        prior, reduced, back = badge("git-drag-start"), badge("count-reduced"), badge("git-back")
        results[app] = dict(before=measure(mid, prior)["changed"], after=measure(mid, end)["changed"],
                            reduced=measure(reduced, back)["changed"], restored=measure(prior, back)["changed"])
    return results


def action_markdown(report):
    out = report.get("actions", {})
    rows = []
    if out.get("fileExit"):
        rows.append("| [文件编辑](compare.html#editing) | GPUI 输入后立即关窗，另一次直接让系统退出应用。退出后从 Core 读回原文。发生写入冲突时，⌘Q 和系统退出请求都保留了编辑器，放弃草稿后相邻的差异标签仍在。 |")
    if out.get("draftExit"):
        rows.append("| [草稿重启](compare.html#again) | GPUI 输入后立即按 ⌘Q，另起进程回到同一会话，逐字核对草稿。 |")
    if out.get("projectReturn"):
        rows.append("| [话题项目](compare.html#topic-draft-end) | GPUI 连接两个隔离的 Core。从非首位项目新建话题，切到另一设备再切回，草稿的项目 ID 和中文正文保持不变。 |")
    if "modifierDraft" in out:
        rows.append(f"| 话题提交键 | GPUI 按 ⌘⇧Enter 和 ⌘⌥Enter，均未新建任务，保留 {out['modifierDraft']} 字草稿。 |")
    if out.get("apiMask"):
        rows.append("| [API 编辑](compare.html#api-edit) | GPUI 更改保存过的服务地址后，密钥占位符消失，换回原地址后重新显示。未填新密钥时回车，Core 中的服务地址保持不变。 |")
    if "terminalSelection" in out:
        v = out["terminalSelection"]
        rows.append(f"| [终端](compare.html#term-tail) | GPUI 在真实终端输出 {v['lines']} 行编号和中文结尾，全选 {v['fullBytes']} 字节。上翻一页仍为全部。局部选择滚出屏幕后，Shift 点击将 3 字节扩到 {v['extendedBytes']} 字节。另核对全屏程序收到的滚轮方向、控制键和鼠标坐标。 |")
    if "stream" in out:
        v = out["stream"]
        rows.append(f"| [流式回复](compare.html#stream-paused) | 同一条回复在第 {v['pause']} 项暂停，再到[第 {v['final']} 项](compare.html#stream-resumed)。Electron 校验全文，GPUI 校验当前回复从 {v['bytes'][0]} 增至 {v['bytes'][1]} 字节、完成状态和底部锚点。 |")
    if "retry" in out:
        v = out["retry"]
        rows.append(f"| [新建话题丢回包](compare.html#topic-failed) | 两端都在 Core 写入后断开响应。重试前后操作编号相同，各上传 {v['uploads']} 次、提交 {v['attempts']} 次，最终各有 [{v['topics']} 个话题](compare.html#topic-created)。 |")
    if "teams" in out:
        rows.append(f"| [竞赛草稿](compare.html#topic-restore) | 明确取消 {out['teams']} 组竞赛后重开，两端都清空。GPUI 另测进程中断恢复，未把恢复计为 Electron 桌面端的基准能力。 |")
    if "clone" in out:
        rows.append(f"| [慢速克隆](compare.html#cloning) | 回环 Git 服务首次响应延迟 {out['clone']['delaySeconds']} 秒。按 Esc 未打断，两端均核对到仓库文件和 Core 登记。[重复克隆](compare.html#clone-exists)保留输入，项目仍各 {out['clone']['projects']} 个。 |")
    if "folder" in out:
        rows.append("| [本地目录](compare.html#local-created) | GPUI 用拖入目录走完整建项流程，另查原生选择框的目录模式、多选和取消。Electron 测试在对话框接口返回隔离路径。未验证系统文件选择器的确认点击。 |")
    if "batch" in out:
        rows.append(f"| [安装说明](compare.html#install-hover) | 两端验证悬停、移入、点击固定、Esc、回车、点外部和[批量命令](compare.html#install-batch)。未执行安装命令。 |")
    if "unavailable" in out:
        rows.append("| [本地 Agent 路径失效](compare.html#agent-unavailable) | 两端用 Core 注册临时命令并移走文件。聚焦搜索、过滤、[窄窗](compare.html#agent-unavailable-narrow)、取消移除后保留，确认后查 Core，注册已消失。 |")
    if "connectors" in out:
        rows.append("| [连接器](compare.html#connector-confirm) | 在隔离 Core 安装两种连接器。取消卸载时 Slack 仍在，确认后只移除 Slack，飞书保留。未绑定外部账号。 |")
    for key, scene, label in (
        ("counter", "count-rise", "拖动后数量变化"),
        ("lifecycle", "again", "关窗与重开"),
        ("keyboard", "ax-return", "键盘与焦点"),
        ("radar", "radar-launched", "雷达发现转任务"),
        ("botPages", "bot-up", "回看交付文件"),
        ("botAnchor", "bot-loaded", "补页后继续滚动"),
        ("termImages", "term-iip", "终端动图"),
        ("termImages", "term-scroll-images", "终端上滚"),
        ("termImages", "term-restored", "终端图像重新显示"),
        ("account", "account-reenter", "删除后继续操作"),
        ("emoji", "emoji-last-picked", "表情末项"),
        ("languages", "language-end", "短窗口选语言"),
        ("imageEdges", "image-panned", "文件预览"),
        ("photoEdges", "photo-zoomed", "聊天大图"),
        ("chart", "chart-search", "搜索与内嵌图表"),
    ):
        if key in out:
            rows.append(f"| [{label}](compare.html#{scene}) | {comparison_detail(report, scene)} |")
    if "panes" in out:
        v = out["panes"]
        clicks = len(v["electronButtonFallback"])
        fallback = f"另有 {clicks} 次改用按钮。" if clicks else ""
        rows.append(f"| [终端分栏](compare.html#term-zoom) | 中文组合输入后，连续三次 ⌘W。GPUI 用快捷键完成 {v['gpuiShortcutCloses']} 次，Electron 自动化窗口用快捷键完成 {3-clicks} 次。{fallback}此项保留输入焦点差异，不能据此断定手动按键也失败。 |")
    if not rows:
        return []
    return ["", "### 操作结果与验证范围", "", "| 操作 | 验证到哪一步 |", "| --- | --- |", *rows]

def functional_table(report):
    lines = ["", "## Mac 操作验收", "",
             "每组脚本只计一次。点流程名可以对照一个代表画面。画面评分与操作通过数分开统计。",
             "", "| 流程 | 脚本通过 | 抽查内容 |", "| --- | ---: | --- |"]
    paired = {r["name"] for r in report["scenes"]}
    for flow in report["workflows"]:
        label = flow["name"]
        if flow["scene"] in paired:
            label = f"[{label}](compare.html#{flow['scene']})"
        lines.append(f"| {label} | {flow['passed']} / {len(flow['tests'])} | {flow['actions']} |")
    lines += ["", "未在真实账号上完成外部服务授权、云端扣费或实体麦克风录制。"
              "自动化测试覆盖可重复操作，不能代替多日实用或辅助功能完整验收。"]
    lines += action_markdown(report)
    if "focusShots" in report:
        lines += ["", "### 键盘与语言", "",
                  "通过测试窗口的 AppKit 辅助功能树定位按钮，按 Tab 和 Shift-Tab 切换焦点，"
                  "用 Enter 与空格打开表单，并按开关状态核对竞赛的开启和关闭。"
                  "关闭后，按键再次打开了原来的表单。",
                  "", "| 打开前 | Esc 退回后 |", "| --- | --- |",
                  "| ![新建话题](screens/ax-create.png) | ![焦点返回原按钮](screens/ax-return.png) |",
                  "", "从会话卡按回车进入。第一次 Esc 收起输入预测，再按一次退出会话。"
                  "核对焦点后按空格，重新打开的任务编号与原任务一致。"
                  "用 GPUI 提交给 AccessKit 的焦点节点和焦点句柄作判断。"
                  "非前台窗口不要求系统级焦点，未运行 VoiceOver。",
                  "", "![回到原会话卡](screens/ax-task.png)", "",
                  "连续切换七种语言，并重启检查已选语言。把窗口缩到 1050 × 488 后，"
                  "上下键、Home、End 和首尾回绕都保持当前选项完整可见。"
                  "下图是 GPUI 的按键过程，未计入双端画面分数。",
                  "", "| End 到末项 | 按 ↓ 回到首项 |", "| --- | --- |",
                  "| ![跳到繁体中文](screens/language-end.png) | ![回到英语](screens/language-first.png) |"]
    if "remoteShots" in report:
        lines += ["", "### 远端回执与三机联通", "",
                  "在同一台 Mac 上启动隔离的 Core，设备间走本机回环。"
                  "网络中断由测试代理制造。每次都先等目标 Core 实际保存启动参数，再断开响应。",
                  "", "| 注入的故障 | 客户端行为 | 核对结果 |", "| --- | --- | --- |",
                  "| 写入回包丢失 | 查询目标设备回执 | 1 次写请求，本机参数未变 |",
                  "| 回包和首次查询都丢失 | 保留编辑框，点保存重试 | 2 次写请求共用 1 个操作编号，仅目标设备更新 |",
                  "", "另将三台 Core 按 A ↔ B ↔ C 连接，A 和 C 没有直连。"
                  "C 上新增工作区后，让刷新结果晚于键盘选择返回。A 的列表从 2 项变为 3 项，"
                  "回车仍指向新建操作。A 读取到 C 的两条 Bot 消息。下图截取 GPUI 的相关区域。完整对照见[空间列表](compare.html#remote-spaces)和[跨设备记录](compare.html#remote-mesh)。",
                  "", "| 刷新后的键盘位置 | 跨两跳读取的对话 |", "| --- | --- |",
                  "| ![Space 列表](screens/remote-spaces.png) | ![Bot 记录](screens/remote-mesh.png) |"]
    return lines


def md_report(report):
    rows = report["scenes"]
    overall = report["summary"]["region"]
    window = report["summary"]["whole"]
    groups = report["groups"]
    tests = report["tests"]
    success = sum(t["ok"] for t in tests.values())
    refs = report["references"]
    sources = sum(t["ok"] for t in refs.values())
    unmatched = report["missingNative"]
    mixed = len({r["capture"] for r in tests.values()})
    linux = report.get("linux")
    count = len(rows) + (len(linux["scenes"]) if linux else 0)
    joint = sum(r["pass"] and r["whole"]["pass"] for r in rows)
    missed = count - joint - (sum(r["pass"] and r["whole"]["pass"] for r in linux["scenes"]) if linux else 0)
    lines = [
        "# Cala 桌面端 · UI 还原度报告",
        "",
        f"[浏览 {count} 组对照](compare.html)　·　[只看 {missed} 组差异](compare.html?review=any)　·　[性能对比](performance.md)　·　[全部数据与截图校验值](ui-data.json)",
        "",
        f"**macOS 目标区域和整窗同时达标 {joint} / {len(rows)} 组。** "
        f"分开统计，目标区域 {overall['passed']} 组、整窗 {window['passed']} 组达标。"
        f"功能脚本通过 {success} / {len(tests)}，Electron 参照采集通过 {sources} / {len(refs)}。"
        "这些数字只覆盖下列测试。不能把像素相似度换算为产品完成度。",
        "",
        "## 常用画面",
        "",
        "| 对照 | 目标区域 F1 | 变化像素 | 平均误差 | 整窗 F1 | 目标区域 |",
        "| --- | ---: | ---: | ---: | ---: | --- |",
    ]
    if batch := report.get("incremental"):
        current = batch["latest"]
        n = sum(r["capture"] == current for r in rows)
        checked = [k for k, t in tests.items() if t["capture"] == current]
        main = "、".join(f"`{k}`" for k in batch["updated"] if tests[k]["capture"] == batch["current"])
        lines[6:6] = [
            f"**增量验收**　Mac 最新构建实跑 {len(checked)} 组，其余 {len(tests)-len(checked)} 组来自先前构建。"
            f"画面对照中 {n} 组使用最新构建，{len(rows)-n} 组沿用。"
            "各批使用同一 Electron、Core 与参照提交。未复测的流程仍有回归风险。", "",
        ]
        if linux:
            if patches := report.get("linuxPatches"):
                latest = patches[-1]["checks"]
                labels = "、".join(v["title"] for v in latest.values())
                lines[8:8] = [f"**Linux 增量**　共 {len(patches)} 批。最新安装包解压后用 X11 实测 {len(latest)} 组，覆盖{labels}。"
                              f"与 Electron 的 {len(linux['scenes'])} 组像素对照及性能数据来自较早构建。两端新包均另测启动、Core 复用和退出。", ""]
            else:
                lines[8:8] = ["Linux 沿用前一轮的验证结果。Mac 包另测启动、Core 复用和退出。", ""]
    by_name = {r["name"]: r for r in rows}
    for name in ("board-light", "board-dark", "board-progress", "session", "long-target", "stream-paused", "stream-resumed",
                 "expanded", "topic", "search", "find", "photo-light", "chart-open",
                 "return-wide", "hunks", "task-terminal", "approval", "bot",
                 "settings", "voice", "devices", "setup-light"):
        if name not in by_name:
            continue
        r = by_name[name]
        result = "达标" if r["pass"] else "待核对"
        lines.append(f"| {scene_link(r)} | {r['edge']:.2f}% | {r['changed']:.2f}% | "
                     f"{r['mae']:.2f} | {r['whole']['edge']:.2f}% | {result} |")
    lines += [
        "",
        "## 分组",
        "",
        "下表的 F1、变化像素和平均误差均取组内中位数。每对截图独立计一次，窄栏、展开态、深色等可能来自同一流程。",
        "",
        "| 分组 | 目标区域达标 | 边缘 F1 | 变化像素 | 平均误差 | 整窗达标 |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for key, group in groups.items():
        g, w = group["region"], group["whole"]
        lines.append(f"| {key} | {g['passed']} / {g['count']} | {g['edge']:.2f}% | "
                     f"{g['changed']:.2f}% | {g['mae']:.2f} | {w['passed']} / {w['count']} |")
    lines += [
        f"| **全部** | **{overall['passed']} / {len(rows)}** | **{overall['edge']:.2f}%** | "
        f"**{overall['changed']:.2f}%** | **{overall['mae']:.2f}** | **{window['passed']} / {len(rows)}** |",
        "",
        f"整窗中位数为边缘 F1 {window['edge']:.2f}%、变化像素 {window['changed']:.2f}%、"
        f"平均误差 {window['mae']:.2f}。大面积相同背景会降低整窗误差，弹层与局部交互应优先看目标区域。",
    ]
    controls = [r for r in rows if "control" in r]
    if controls:
        lines += ["", "### 滚动差异复查", "",
                  "在对照页切换「诊断」可查看原图和单独改变一个条件后的截图。只用原始对照计分。", "",
                  "| 场景 | 目标区域边缘 F1 | 诊断 F1 | 动了哪一项 |", "| --- | ---: | ---: | --- |"]
        for r in controls:
            v = r["control"]
            lines.append(f"| [{r['caption']}](compare.html#{r['name']}) | {r['edge']:.2f}% | {v['edge']:.2f}% | {v['detail']} |")
    lines += functional_table(report)
    if batch:
        lines += ["", "### 增量记录", "",
                  f"初版 `{batch['previous'][:12]}`，首轮增量 `{batch['current'][:12]}`，最新 `{current[:12]}`。"
                  "每张图与操作脚本的归属见原始数据中的 capture。", "",
                  f"仍使用首轮增量结果的流程有 {main}。"]
        for digest, names in batch.get("patches", {}).items():
            lines += ["", f"补丁 `{digest[:12]}` 有 {len(names)} 组复测记录，覆盖 "
                      + "、".join(names) + "。"]
        retried = [k for k in checked if any(not t["ok"] and t["capture"] == current
                   for t in tests[k].get("previous", []))]
        if retried:
            lines += ["", "同一构建曾失败，单独复测通过的有 " + "、".join(retried) + "。"]
    if "photoGeometry" in report:
        photo = report["photoGeometry"]
        a, b = [photo[k] for k in RENDERERS]
        offset = max(abs(l-r) for l, r in zip(a["bounds"], b["bounds"], strict=True))
        lines += ["", "### 图片缩放与细纹", "",
                  f"在[展开大图](compare.html#photo-expanded)中，棋盘格图块的四条边最大偏差为 {offset} px。"
                  "取同一块 290 × 159 px 的内部纹理，左上角 (630, 341)。"
                  f"以 28 色阶为阈值，Electron 检出 {a['edges']:,} 个边缘像素，GPUI 检出 {b['edges']:,} 个。"
                  "缩略图采样方式会影响这些细纹，图块边界对齐也可能导致不同的边缘得分。原评分保留全部纹理。"]
    if "draftGeometry" in report:
        lines += ["", "### 长草稿", "",
                  "粘贴 24 行中英文，量取蓝色外框和每行深色字形上沿。外框目标偏差不超过 1 px，完整行数应一致。"
                  "两端行高均为 19.5 px。GPUI 以实际窗口高度计算可见区域，末行光标须完整可见。"
                  "外框和行数相同仍可能存在字形偏移，这些差异完整计入总分。",
                  "", "| 场景 | 外框上沿、下沿 Electron | 外框上沿、下沿 GPUI | 完整行数 | 字形上沿最大偏差 |",
                  "| --- | ---: | ---: | ---: | ---: |"]
        for key, sample in report["draftGeometry"].items():
            a, b = sample["electron"], sample["native"]
            lines.append(f"| {scene_link(by_name[key])} | {a['frame'][0]}、{a['frame'][1]} | "
                         f"{b['frame'][0]}、{b['frame'][1]} | {len(b['lines'])} | {sample['maxDelta']} px |")
    if "terminal" in report:
        lines += ["", "### 终端", "",
                  "在真实 shell 中用 `stty size` 读取行列数。输出 001 至 240 后，拖动滚动条到顶再回到底部，"
                  "逐像素比较数字栏。另用「核对 checkout/137 号的退款记录 · 中文 Rust 完成」验证分栏时的换行和选择。"
                  "单行宽度取第一行深色字形的左右边缘，目标为两端差不超过 2 px，展开后回到原宽。",
                  "", "| 系统 | 客户端 | 单栏、双栏、三栏的列 × 行 | 到顶变化 | 回到底部变化 | 分栏前 → 恢复后字宽 |",
                  "| --- | --- | --- | ---: | ---: | ---: |"]
        for os, target in (("macOS", report), ("Linux", linux)):
            if not target or "terminal" not in target:
                continue
            for client, sample in target["terminal"].items():
                dims = "、".join(f"{cols} × {rows}" for rows, cols in sample["cells"])
                geo = sample["pixels"]
                lines.append(f"| {os} | {client} | {dims} | {geo['top']:.2f}% | {geo['return']:.2f}% | "
                             f"{geo['before']} → {geo['after']} px |")
        lines += ["", "macOS 的 GPUI 直接检查[跨行选区](compare.html#term-selected)及[恢复宽度](compare.html#term-restored-width)后的选区，共 60 字节。"
                  "换行不能额外插入换行符。"]
        if linux and "terminal" in linux:
            lines[-1] += "Linux 两端还在独立 X11 剪贴板上核对两次复制的内容，均与原文逐字相同。"
        if "firstRows" in report["terminal"]["GPUI"]["pixels"]:
            lines += ["", "用同一客户端前十行的末位数字辨认终端行号，每次检查十个连续数字。"
                      "下面是 240 行历史中窗口第一行的编号。Mac 两端都注入每次 50 px，Linux 用 X11 滚轮事件，另用剪贴板逐次复核。"
                      "原始图像协议测试的每次 86 px 保留在上表，两个测试分开计分。",
                      "", "| 平台 | 客户端 | 起点 | 上滚 1 次 | 累计 18 次 | 反向 18 次 |",
                      "| --- | --- | ---: | ---: | ---: | ---: |"]
            for system, target, prefix in (("Mac", report, ""), ("X11", linux, "linux-")):
                if not target or "terminal" not in target:
                    continue
                for client, sample in target["terminal"].items():
                    if "firstRows" in sample["pixels"]:
                        start, one, many, back = sample["pixels"]["firstRows"]
                        lines.append(f"| {system} | {client} | {start} | [{one}](compare.html#{prefix}term-wheel-one) | "
                                     f"[{many}](compare.html#{prefix}term-wheel-many) | [{back}](compare.html#{prefix}term-wheel-back) |")
    if linux and linux.get("installClipboard"):
        count = linux["installClipboard"]["GPUI"]
        lines += ["", f"X11 [安装命令](compare.html#linux-install-copy)跨行复制，两端各 {count} 字节，"
                  "系统剪贴板内容逐字匹配 Core。未执行安装。"]
    if "history" in report:
        lines += history_markdown(report["history"])
    if "monitor" in report:
        lines += ["", "### 资源监视器", "",
                  "两端实时读取各自的进程、CPU 和内存。进程的名称、顺序、数值和数量会直接改变画面，"
                  "所以另量取[按类型分组](compare.html#resource-types)和[展开 Cala](compare.html#resource-process)的弹窗边界。"
                  "用白色面板区定位上沿、下沿，识别分组色点和缩进的文字行。每行增高取上下沿差值的变化除以实测行数。"
                  "此处只核对布局，内存结论见[性能报告](performance.md)。",
                  "", "| 客户端 | 收起上沿 | 展开上沿 | 下沿 | 进程行数 | 每行增高 |",
                  "| --- | ---: | ---: | ---: | ---: | ---: |"]
        for app, stats in report["monitor"].items():
            ys = stats["bounds"]
            label = "GPUI" if app == "native" else "Electron"
            lines.append(f"| {label} | {ys['resource-types'][0]} | {ys['resource-process'][0]} | "
                         f"{ys['resource-process'][1]} | {len(stats['centers'])} | {stats['rowHeight']:g} px |")
        lines += ["", "保留两端实际进程结构和全部像素差异。macOS 的 GPUI 面板只计入主客户端和 Core 报告的进程，"
                  "系统启动的 WebKit 辅助进程在网页专项实验中另行采样。"]
    if "returnToBot" in report:
        diff = report["returnToBot"]["differentPixels"]
        lines += [
            "", "### 从任务摘要跳回原文", "",
            "文件列表滚到末尾后，点顶部任务摘要，跨页展开早前的工作，再点返回。"
            "分别比较两个客户端各自[跳转前](compare.html#bot-summary)和[返回后](compare.html#bot-summary-return)的会话正文。"
            "取 704 × 560 像素，左上角 (494, 170)，逐像素比较 RGB，不设容差。"
            f"Electron 有 {diff['electron']:,} 个像素变化，GPUI 有 {diff['native']:,} 个。"
            "该附加检查不改变两端对照的评分。"
        ]
    if "fileFind" in report:
        positions = report["fileFind"]["centerY"]
        delta = abs(positions["native"] - positions["electron"])
        lines += [
            "", "### 文档查找定位", "",
            "在 100 条中文回单中从[首处](compare.html#lookup-first)跳到[最后一处](compare.html#lookup-last)，"
            "回到页首，查找[第 50 笔](compare.html#lookup-middle)。"
            f"当前命中的橙色高亮中心距窗口顶部，Electron 为 {positions['electron']:g} 像素，"
            f"GPUI 为 {positions['native']:g} 像素，相差 {delta:g} 像素。"
            "取正文区域内橙色像素上下界的中心，定位目标为相差不超过 2 像素。"
            "高亮条高度另计入原有像素差异。"
        ]
    pending = [r for r in rows if not r["pass"]]
    if pending:
        lines += [
            "",
            "## 优先核对",
            "",
            f"macOS 有 {len(pending)} 组未过区域阈值。按核对重点归类，均保留原分数。[只看未过线画面](compare.html?review)。",
            "",
            "| 核对重点 | 画面 | 边缘 F1 | 变化像素 |",
            "| --- | --- | ---: | ---: |",
        ]
        for r in sorted(pending, key=lambda r: (review_label(report, r["name"]), r["edge"])):
            lines.append(f"| {review_label(report, r['name'])} | {scene_link(r)} | {r['edge']:.2f}% | {r['changed']:.2f}% |")
    outside = [r for r in rows if r["pass"] and not r["whole"]["pass"]]
    if outside:
        lines += ["", "### 区域达标，整窗仍有差异", "",
                  f"另有 {len(outside)} 组只在整窗未过线。点击画面可直接核对窗口其余部分。", "",
                  "| 画面 | 整窗 F1 | 整窗变化像素 |", "| --- | ---: | ---: |"]
        for r in sorted(outside, key=lambda r: r["whole"]["edge"]):
            w = r["whole"]
            lines.append(f"| [{r['caption']}](compare.html?full#{r['name']}) | {w['edge']:.2f}% | {w['changed']:.2f}% |")
    if "topic-tray-narrow-end" in by_name:
        lines += ["", "连续移除两份附件后缩至 320 px 宽，两端在[同一位置](compare.html#topic-tray-narrow)保留 256 px 横向偏移。"
                  "再横滚到[最后一份](compare.html#topic-tray-narrow-end)，对照移除按钮和外层表单位置。"]
    if linux:
        roi = linux["summary"]["region"]
        full = linux["summary"]["whole"]
        lines += [
            "", "## Linux 桌面对照", "",
            f"目标区域 {roi['passed']} / {roi['count']} 达标，整窗 {full['passed']} / {full['count']} 达标。"
            f"区域边缘 F1 中位数 {roi['edge']:.2f}%，变化像素中位数 {roi['changed']:.2f}%。",
            "",
            "Ubuntu arm64 虚拟机，Xvfb + Openbox，软件渲染。两个正式构建均通过 X11 键鼠事件操作，"
            f"按 1440 × 868 的应用内容区直接读屏。Electron 菜单实测 {linux['viewport']['menu']} 像素，未计入内容区。"
            "区域和阈值沿用上表，单独统计。",
            "", "| 画面 | 区域 F1 | 变化像素 | 整窗 F1 | 区域结论 |", "| --- | ---: | ---: | ---: | --- |",
        ]
        for r in linux["scenes"]:
            label = "达标" if r["pass"] else "待核对"
            lines.append(f"| {scene_link(r)} | {r['edge']:.2f}% | {r['changed']:.2f}% | "
                         f"{r['whole']['edge']:.2f}% | {label} |")
        lines += ["", "### 粘贴与滚动", "",
                  "在新建话题中粘贴 24 行，再从首行跳回末行。比较正文左侧 191 × 270 像素，含行号，避开闪烁光标。"
                  "从末尾按 Ctrl + Shift + Home 反选，逐字核对系统剪贴板的 1,118 字节。"
                  "另在三栏终端中拖动底部滚动条到最左，再拖回最右，读取滑块位置。", "",
                  "| 客户端 | 粘贴后与跳回末行的差异 | 首行与末行的差异 | 滑块横坐标 px |",
                  "| --- | ---: | ---: | --- |"]
        for client, stats in linux["draftPosition"].items():
            xs = " → ".join(map(str, linux["terminalTrack"][client]))
            lines.append(f"| {client} | {stats['pasteToEnd']:.3f}% | {stats['startToEnd']:.3f}% | {xs} |")
        lines += ["", "### 20 组竞赛的末项", "",
                  "先下滚一格，再反向一格回到起点。连续滚动 32 格，停顿 740 ms，继续 7 格，再滚 5 格检查位置是否稳定。"
                  "取名单内 321 × 480 px，排除滚动条和计时。用中部 295 × 230 px 定位同一批文字，测量单格位移和后 7 格触发的外层位移。",
                  "", "| 客户端 | 单格 | 反向复位后差异 | 外层移动 | 第 32 → 39 格变化像素 | 第 39 → 44 格变化像素 |",
                  "| --- | ---: | ---: | ---: | ---: | ---: |"]
        for client, value in linux["raceEnd"].items():
            lines.append(f"| {client} | {value['first']} px | {value['reverse']:.3f}% | {value['outer']} px | {value['toBottom']:.3f}% | {value['after']:.3f}% |")
        trials = linux["accountFocus"]["trials"]
        lines += ["", "### 删除测试账号后再按回车", "",
                  "每轮独立启动，先点击「添加账号」留图，关闭后删除同一测试账号。用 Esc 和回车分别取消，再用 Tab 和回车确认删除。"
                  "逐次向 Core 核对剩余的两个账号。再按回车，用同轮弹窗、列表两张截图判断焦点是否回到添加按钮。"
                  "取弹窗所在的 465 × 281 px 区域，对应画面变化像素低于 2% 才认定结果，其他标为未判定。上表用第一轮截图。",
                  "", "| 客户端 | 打开添加窗口 | 仍在列表 | 未判定 |", "| --- | ---: | ---: | ---: |"]
        for client, results in trials.items():
            values = [x["result"] for x in results]
            lines.append(f"| {client} | {values.count('opened')} / {len(values)} | "
                         f"{values.count('list')} | {values.count('unknown')} |")
        lines += ["", "[Electron 源码](../../desktop/src/shared/settings/AgentModelsSettings.tsx)在删除成功后调用 "
                  "`finishEdit('new')`，尝试把焦点放回添加按钮。GPUI 保留这个键盘路径。"
                  "若同一按键出现不同结果，按实际画面计分。"]
        if patches := report.get("linuxPatches"):
            lines += ["", "### Linux 安装包增量验收", "",
                      "每行单独核对解压后的桌面程序和 Core。按实际测试批次列出，同一项可能多次验证。", "",
                      "| 桌面程序 SHA-256 前缀 | 流程 | 检查项 |", "| --- | ---: | --- |"]
            for batch in patches:
                labels = "、".join(v["title"] for v in batch["checks"].values())
                lines.append(f"| `{batch['sha256'][0][:12]}` | {len(batch['checks'])} | {labels} |")
        checks = linux["interactions"]
        lines += ["", f"另有 {len(checks)} 组独立启动的交互检查，逐组核对构建哈希。"
                  "没有程序断言的场景标为操作留图，和双端像素比较分开统计。",
                  "", "| 操作 | 验证 |", "| --- | --- |"]
        for entry in checks.values():
            label = f"通过 {len(entry['checks'])} 项断言" if entry["checks"] else "操作留图"
            lines.append(f"| {entry['title']} | {label} |")
        if "wayland/webclip" in checks:
            lines += [
                "", "### Wayland · 跨组件复制", "",
                "在 Weston 中取消 Cala 进程的 DISPLAY，按 2880 × 1736、2 倍缩放实测。"
                "输入框的中文取自测试会话的下一句建议，追加 Cala，复制到网页已有的 Hello 后面。"
                "从网页剪切回聊天框，加上 Next，再粘回网页。网页报告的四次输入结果依次是 Hello、"
                "合并后的中英文、空字符串和带 Next 的全文。另检查标题栏高度、剪切前后字形和关闭状态。",
                "", "| 聊天框选中 | 网页剪切后 | 粘回聊天框 |", "| --- | --- | --- |",
                "| ![复制](screens/wayland-source.png) | ![剪切](screens/wayland-web-cut.png) | "
                "![粘贴](screens/wayland-from-web.png) |",
                "", "X11 由外层测试驱动使用。四组 1 倍缩放的内嵌网页、PDF 和图表检查也用独立的 Wayland 连接。"
                "快捷键仅验收了隔离环境中的绑定、撤销、恢复及误触发检查。未实测真实桌面授权、跨应用切焦点、富文本剪贴板或实体显卡。"
            ]
    if "appkit" in report:
        stats = marked_text(report["appkit"])
        lines += ["", "## 中文输入", "",
                  f"**Mac · GPUI {stats['rounds']} 轮**　通过 AppKit 设置拼音组合、更新成汉字并提交。"
                  "逐轮检查带表情的两行混排、撤销、重做和取消，最终只发送一条，逐字核对 Core 收到的消息。"
                  "将系统返回的标记范围与 Metal 画出的下划线对照，"
                  f"200 次定位中水平起点最大偏差 {stats['worstX']:g}、宽度最大偏差 {stats['worstWidth']:g} 个逻辑像素。"
                  "未切换用户输入法，也未实测 Mac 系统候选面板。"]
        if "ime" in report["actions"]:
            rounds = report["actions"]["ime"]["rounds"]
            lines += ["", f"**Electron {rounds} 轮**　通过 Chromium 输入接口复测同组操作，核对撤销、重做、取消及单条回执。"
                      "拼音阶段 Electron 有黄色底纹，GPUI 使用下划线。两种输入接口的候选面板表现不能据此推断。"]
        lines += ["", "| Mac | [拼音](compare.html#ime-spelling) | [选词后](compare.html#ime-converted) |",
                  "| --- | --- | --- |",
                  "| Electron | ![拼音](screens/electron-ime-spelling.png) | ![汉字](screens/electron-ime-converted.png) |",
                  "| GPUI | ![拼音](screens/native-ime-spelling.png) | ![汉字](screens/native-ime-converted.png) |"]
    if linux and "composition" in linux["interactions"]:
        stats = pinyin(linux["interactions"]["composition"]["positions"])
        lines += ["", f"**Linux X11 · {stats['rounds']} 轮**　真实 fcitx5 拼音输入法，通过 X11 逐键输入，在两行间变换选词位置。"
                  f"逐轮读屏确认候选框左边缘与光标最大横向偏差 {stats['worstX']} px，"
                  f"候选框上缘位于光标底部下方 {stats['minY']}–{stats['maxY']} px。"
                  "逐轮用剪贴板核对撤销、重做和取消后的内容。组词期间无误发，最终一条消息与 Core 记录逐字一致。"
                  "样本交替输入「中文」和「输入」，不代表其他输入法、词库或语言的覆盖率。"]
    if linux and "wayland/composition" in linux["interactions"]:
        stats = pinyin(linux["interactions"]["wayland/composition"]["positions"], "preedit")
        lines += ["", f"**Linux 原生 Wayland · {stats['rounds']} 轮**　Sway 1.10.1、wlroots 0.18.2 和 Fcitx 5.1.7。"
                  "客户端和输入法都未设置 DISPLAY。用相同两行内容逐轮验收选词、撤销、重做、取消和最终一次发送。"
                  f"拼音直接显示在输入框内，候选框与拼音下划线起点的横向最大偏差 {stats['worstX']} px，"
                  f"上缘距下划线 {stats['minY']}–{stats['maxY']} px。这个参照点和 X11 的光标底部不同。",
                  "", "![Wayland 拼音下划线与候选框](screens/wayland-ime.png)", "",
                  "兼容性限制　同一份客户端在 Ubuntu 24.04 自带的 Sway 1.9 中能看见拼音，未能显示候选框。"
                  "本项只计入支持候选窗口的组合，不外推到其他桌面环境。"]
    bubbles = report.get("bubbles")
    if bubbles:
        native, reference = bubbles["native"], bubbles["electron"]
        worst = max(abs(v["offset"]) for v in native.values())
        gap = max(abs(v["offset"] - reference[k]["offset"]) for k, v in native.items())
        lines += [
            "",
            "## 首句气泡",
            "",
            "| Electron 基准 | GPUI 修正前 | GPUI 本次 |",
            "| --- | --- | --- |",
            "| ![原版](screens/bubble-reference.png) | ![修正前](screens/bubble-before.png) | ![修正后](screens/bubble-after.png) |",
            "",
            "原来的 GPUI 标签用了 20 px 行高，气泡最小高度 40 px，多出的空间留在下方。"
            "现在行高为字号的 1.6 倍，上下各留 8 px 内边距。",
            "",
            f"使用 2× 原图测量字形与气泡的像素边界，再缩至 1× 逐像素核对整窗中的相同位置。{len(native)} 组样本中，GPUI 最大中心偏移 {worst:g} px，"
            f"与 Electron 的偏移差最大 {gap:g} px。换字体和字形可能改变结果。",
            "",
            "| 字号或情景 | Electron 上 / 下 | GPUI 上 / 下 | 高度 E / G |",
            "| --- | ---: | ---: | ---: |",
        ]
        labels = dict(dark="深色", hit="搜索高亮", cancel="退出搜索", auto="自动换行")
        labels["return"] = "手动换行"
        for key, g in native.items():
            e = reference[key]
            lines.append(f"| {labels.get(key, key)} | {e['top']:g} / {e['bottom']:g} | "
                         f"{g['top']:g} / {g['bottom']:g} | {e['height']:g} / {g['height']:g} |")
    if report.get("shortNav"):
        lines += [
            "", "## 短窗口设置", "",
            "| 修正前 | 修正后 |", "| --- | --- |",
            "| ![压缩的导航](screens/nav-before.png) | ![滚动至底部](screens/nav-after.png) |",
            "",
            "1050 × 402 下，导航原先挤在一起，标题被裁切，项目入口无法点击。"
            "保留每行高度并允许独立滚动后，两端都能从[首屏](compare.html#settings-short)"
            "[滚到底部](compare.html#settings-short-tail)，打开[项目设置](compare.html#settings-short-projects)并返回。",
        ]
    lines += [
        "",
        "## 样本与边界",
        "",
        f"- 参照为 Cala Electron 桌面端，仓库基线 `{report['base']}`。GPUI 使用同一份 Core 协议、翻译与图标。"
        "采集端使用隔离的临时 Core、Git 仓库和可重复的 Agent 协议输入，未使用用户账户。",
        f"- macOS arm64，中文。默认窗口为 1440 × 868，另测 1030 × 810、392 × 550、320 × 650。两端均按实际尺寸的两倍采集。先依据截图嵌入的 ICC 配置转换至 sRGB，无配置的 GPUI 帧按 sRGB 读取。每组 2 × 2 像素取均值还原到逻辑尺寸，半数取偶。"
        "WebKit 和 PDF 原生子视图单独采集后按实际边界合入。",
        "- 同一场景使用同一固定矩形，范围见 [画面清单](../../scripts/desktop/ui_scenes.py)。"
        "没有平移配准、局部遮挡或差异掩码。临时目录、分支名、时钟、光标、模型大小和系统字体均会影响读数。",
        "- 目标为边缘 F1 ≥ 90% 且变化像素 ≤ 5%，按未四舍五入的值判断。"
        "边缘取 RGB 任一通道与左邻或上邻差 ≥ 28 的点，水平及垂直各容许 2 px，双向命中率求调和平均。"
        "任一通道差 > 16 计入变化面积。平均误差为各像素各通道的绝对差均值，范围 0–255。",
        "- [计算脚本](../../scripts/desktop/screen_metrics.py) 对发布的无损 WebP 解码后比对 RGB 校验值。"
        "可以使用 `python3 scripts/desktop/ui-report.py --verify` 独立重算。",
        f"- 功能脚本涉及 {mixed} 个采集程序构建。各次时间、二进制 SHA-256、失败及复测记录见数据文件。"
        f"成功的 GPUI 用例中另有 {len(report['nativeOnly'])} 张没有同名 Electron 对照，未计入分母。",
        "- 配对入口和链接页不随报告分发。单格纠错画面使用不足 8 位的测试数字。截图不能证明真实输入法候选窗、系统权限、远端账号、全天稳定性或平台兼容性。"
        "详见[交付说明](README.md)。",
    ]
    def modes(records):
        standard = sum(r.get("overlay") == [False] for r in records.values())
        overlay = sum(r.get("overlay") == [True] for r in records.values())
        return f"常显 {standard} 组，悬浮 {overlay} 组，未记录或混合 {len(records)-standard-overlay} 组"

    trees = sum(r.get("accessibilityWindows", 0) for r in tests.values())
    lines += [f"- 本轮 macOS 采集按进程设定滚动条。Electron 实际记录为{modes(refs)}。GPUI 为{modes(tests)}。"
              f"共 {trees} 个采集窗口记录到原生辅助功能已启用。该计数不代表读屏器全流程验收。"]
    for label, records in (("GPUI", tests), ("Electron", refs)):
        failed = [key for key, record in records.items() if not record["ok"]]
        retried = [key for key, record in records.items() if record["ok"] and any(
            not v["ok"] for v in record.get("previous", []))]
        seeded = [k for k, record in records.items() if record.get("seedRetries")]
        if seeded:
            lines.append(f"- {label} 在启动前因 Git 工作树错误重新准备了以下测试目录一次，"
                         + "、".join(seeded) + "。没有重放客户端操作。")
        if failed:
            lines.append(f"- {label} 最近一次未通过的组有 " + "、".join(failed) + "。")
        if retried:
            lines.append(f"- {label} 在同一采集目录中曾失败、修正或重跑后通过的有 " + "、".join(retried) +
                         "。汇总采用各项最近一次的结果，历史记录保留在原始数据里。")
    worktrees = [f"{client} {k}" for client, records in (("GPUI",tests),("Electron",refs))
                 for k,r in records.items() if any(
        not p["ok"] and p.get("failure") == "git-worktree-commondir"
        for p in r.get("previous", [])
    )]
    if worktrees:
        lines += ["", "较早的采集里，" + "、".join(worktrees) +
                  " 在准备工作区时出现过 Git 错误。Core 执行竞赛检出时未能读取相邻工作树的 `commondir` 文件，"
                  "客户端尚未启动。这里保留该失败记录，复测保持 Core 源码不变。"]
    if unmatched:
        lines += ["", "有 Electron 参照但缺少有效 GPUI 对照的场景有 " + "、".join(unmatched) + "。"]
    failed = [name for name, t in tests.items() if not t["ok"]]
    if failed:
        lines += ["", "未通过的脚本有 " + "、".join(failed) + "。"]
    return "\n".join(lines) + "\n"


IME_CROPS = {key: (476, 732, 650, 800) for key in ("ime-spelling", "ime-converted")}


def retina_proofs(folder, assets, boxes):
    """Keep subpixel evidence. The WebP pairs are deliberately 1x."""
    from PIL import Image
    from screen_metrics import srgb
    digests = {}
    for key, box in boxes.items():
        for app in RENDERERS:
            file = f"{app}-{key}.png"
            with Image.open(folder / file) as source:
                assert source.size == (2880, 1736)
                crop = srgb(source.crop(tuple(v * 2 for v in box)))
                crop.info.clear()
                crop.save(assets / file)
            digests[file] = hashlib.sha256((assets / file).read_bytes()).hexdigest()
    return digests


def verify_proofs(assets, data):
    from PIL import Image
    import numpy as np
    from screen_metrics import read_rgb
    boxes = {}
    if "appkit" in data:
        boxes.update(IME_CROPS)
    if "bubbles" in data:
        boxes.update(BUBBLE_CROPS)
    for key, box in boxes.items():
        x, y, right, bottom = box
        for app in RENDERERS:
            name = f"{app}-{key}"
            file = assets / (name + ".png")
            assert hashlib.sha256(file.read_bytes()).hexdigest() == data["retina"][file.name]
            pixels = read_rgb(file, scale=2, size=(right-x, bottom-y))
            with Image.open(assets / (name + ".webp")) as scene:
                assert np.array_equal(scene.crop(box), pixels), name
            assert np.ptp(pixels) > 32, name


def bubble_crops(assets):
    from PIL import Image
    for app, key, name, box in (
        ("electron", "bubble-15", "bubble-reference", (1283, 167, 1425, 225)),
        ("native", "bubble-15", "bubble-after", (1283, 167, 1425, 225)),
        ("native", "bubble-wrap", "bubble-wrap", (1273, 535, 1415, 617)),
    ):
        x, y, *_ = BUBBLE_CROPS[key]
        with Image.open(assets / f"{app}-{key}.png") as im:
            yield name, im.crop(tuple(2*(v-origin) for v, origin in zip(box, (x, y, x, y))))


def marked_text(appkit):
    pairs = list(zip(appkit["points"], appkit["lines"], strict=True))
    assert len(pairs) == 200
    assert len({p[1] for p, _ in pairs}) >= 2
    for (x, y, width, height), (u, v, ink) in pairs:
        assert abs(x-u) <= 1 and abs(width-ink) <= 1 and y <= v <= y+height
    return dict(rounds=len(pairs)//2,
                worstX=round(max(abs(p[0]-line[0]) for p, line in pairs), 2),
                worstWidth=round(max(abs(p[2]-line[2]) for p, line in pairs), 2))


def pinyin(positions, anchor="caret"):
    assert [p["index"] for p in positions] == list(range(1, 101))
    assert len({p["candidate"][0] for p in positions}) >= 15
    assert len({p["candidate"][1] for p in positions}) >= 2
    dx = max(abs(p["candidate"][0] - p[anchor][0]) for p in positions)
    dy = [p["candidate"][1] - p[anchor][1] for p in positions]
    low, high = (1, 10) if anchor == "preedit" else (6, 20)
    assert dx <= 2 and low <= min(dy) <= max(dy) <= high
    return dict(rounds=len(positions), worstX=dx, minY=min(dy), maxY=max(dy))


MONITOR = ("resources", "resource-memory", "resource-menu", "resource-types", "resource-process")


def monitor_geometry(assets):
    """Measure the monitor panel, then count process lines between the group dots."""
    import numpy as np
    from PIL import Image

    def bands(mask):
        filled = np.flatnonzero(mask)
        return [(int(a[0]), int(a[-1]+1))
                for a in np.split(filled, np.flatnonzero(np.diff(filled) > 3) + 1) if len(a) >= 4]

    result = {}
    for app in RENDERERS:
        bounds = {}
        for name in MONITOR:
            with Image.open(assets / f"{app}-{name}.webp") as image:
                pixels = np.asarray(image.convert("RGB"))
            panel = pixels[210:817, 20:401].min(axis=2) > 251
            light = np.flatnonzero(panel.mean(axis=1) > 0.66)
            bounds[name] = [int(light[0]+210), int(light[-1]+211)]
        # Last scene shows processes expanded. Exclude the chart and footer.
        y, bottom = bounds["resource-process"]
        table = pixels[y+217:bottom-47]
        dots = bands((np.ptp(table[:, 48:58], axis=2) > 37).any(axis=1))
        assert len(dots) == 4, (app, dots)
        rows = bands((table[:, 76:253].min(axis=2) < 172).sum(axis=1) > 2)
        lines = [(a+b)/2 + y+217 for a,b in rows if all(b < lo or a > hi for lo,hi in dots)]
        delta = bounds["resource-types"][0] - y
        result[app] = dict(bounds=bounds, centers=lines, growth=delta, rowHeight=delta/len(lines))
    return result


def bot_return(assets):
    """Supplementary within-client comparison of the 704px conversation column."""
    from PIL import Image
    import numpy as np

    box = (494, 170, 1198, 730)
    changed = {}
    for app in RENDERERS:
        views = []
        for scene in ("bot-summary", "bot-summary-return"):
            with Image.open(assets / f"{app}-{scene}.webp") as picture:
                views.append(np.asarray(picture.convert("RGB").crop(box)))
        changed[app] = int(np.any(views[0] != views[1], axis=-1).sum())
    return dict(box=list(box), differentPixels=changed)


def file_find(assets):
    """Measure the actual highlighted line, independent of scroll state."""
    from PIL import Image
    import numpy as np
    box = (737, 275, 1147, 841)
    centers = {}
    for app in RENDERERS:
        with Image.open(assets / f"{app}-lookup-middle.webp") as picture:
            r, g, b = np.asarray(picture.convert("RGB").crop(box)).transpose(2, 0, 1)
        y, _ = np.nonzero((r > 240) & (g < 200) & (g > 150) & (b < 110))
        assert len(y) > 0, f"{app} missing active match"
        centers[app] = box[1] + float(y.min() + y.max() + 1) / 2
    return dict(box=list(box), centerY=centers,
                passed=abs(centers["native"] - centers["electron"]) <= 2)


DRAFT_SCENES = ("topic-draft-start", "topic-draft-end", "topic-draft-narrow")


def draft_geometry(assets):
    from PIL import Image
    import numpy as np

    result = {}
    for name in DRAFT_SCENES:
        narrow = name.endswith("narrow")
        left, right, top, bottom = (50, 300, 193, 415) if narrow else (494, 744, 258, 535)
        sample = {}
        for app in RENDERERS:
            with Image.open(assets / f"{app}-{name}.webp") as image:
                strip = np.asarray(image.convert("RGB"), np.int16)[:, left:right]
            frame = np.flatnonzero((strip[:, :, 2] - strip[:, :, 0] > 33).mean(axis=1) >= .92)
            ink = np.flatnonzero((strip[top:bottom].max(axis=2) < 180).sum(axis=1) > 11) + top
            lines = [int(g[0]) for g in np.split(ink, np.flatnonzero(np.diff(ink) > 2) + 1) if len(g) >= 7]
            assert len(lines) == (11 if narrow else 14), (app, name, lines)
            sample[app] = {"frame": [int(frame[0]), int(frame[-1])+1], "lines": lines}
        def delta(key):
            return max(abs(a - b) for a, b in zip(sample["electron"][key], sample["native"][key], strict=True))
        assert delta("frame") <= 1, sample
        sample["maxDelta"] = delta("lines")
        result[name] = sample
    return result


PTY_SCENES = {"term-top", "term-tail", "term-return", "term-long", "term-restored-width", "term-selected", "term-wrapped"}


def terminal_first_rows(pixels):
    # Use the known 001–010 in this client's own terminal as digit templates.
    # Fixed 18 px cell height. Read several rows to reject an ambiguous digit.
    import numpy as np

    def grid(name):
        return pixels(name, (733, 203, 757, 203+18*10))[:, :, 1].reshape(10, 18, 24)

    sample = np.roll(grid("top")[:, :, 16:23], 1, axis=0)

    def first(name):
        crop = grid(name)
        numbers = np.zeros(10, dtype=int)
        for x in (1, 9, 16):
            # The middle cell begins on a half-pixel boundary at 2x.
            left, right = (crop[:, None, :, p:p+7] for p in (x-1, x))
            error = np.minimum.reduce([np.abs(candidate - sample).mean(axis=(2, 3))
                                       for candidate in (left, right, (left + right) / 2)])
            numbers = numbers * 10 + error.argmin(axis=1)
        assert np.all(np.diff(numbers) == 1), (name, numbers)
        return int(numbers[0])

    values = [first(name) for name in ("return", "wheel-one", "wheel-many", "wheel-back")]
    assert values[0] == values[-1] and values[0] > values[1] > values[2]
    return values


def terminal_geometry(assets, renderer, linux):
    from PIL import Image
    import numpy as np

    def pixels(scene, box):
        prefix = "linux-" if linux else ""
        with Image.open(assets / f"{renderer}-{prefix}term-{scene}.webp") as img:
            return np.asarray(img.convert("RGB").crop(box), dtype=np.int16)

    def width(scene):
        im = pixels(scene, (730, 203, 1147, 221))
        x = np.where(im.max(axis=2) < 168)[1]
        return int(x.max() - x.min() + 1)

    digits = (733, 203, 760, 830)
    baseline = pixels("tail", digits)

    def delta(scene):
        diff = np.max(abs(baseline - pixels(scene, digits)), axis=2)
        return round(float(np.mean(diff > 16) * 100), 4)

    widths = [width(s) for s in ("long", "restored-width")]
    assert 330 < widths[0] < 380 and abs(widths[0] - widths[1]) <= 2, widths
    assert delta("top") > 10 and delta("return") <= 0.1, (delta("top"), delta("return"))
    results = {"top": delta("top"), "return": delta("return"), "before": widths[0], "after": widths[1]}
    prefix = "linux-" if linux else ""
    if (assets / f"{renderer}-{prefix}term-wheel-back.webp").exists():
        results["firstRows"] = terminal_first_rows(pixels)
    return results


def terminal_receipts(folder, assets, linux=False):
    result = {}
    for client, renderer in zip(("Electron", "GPUI"), RENDERERS):
        if linux:
            log = folder / f"grid-{client}" / "run.log"
        else:
            case = "reference-termScroll" if client == "Electron" else "tools-scrollback"
            log = folder / "logs" / f"{case}.log"
        lines = log.read_text().splitlines()
        cells = []
        for part in ("single", "half", "third"):
            size = next(s for s in lines if s.startswith("PASS PTY " + part + " "))
            cells.append([int(x) for x in size.split()[-2:]])
        entry = {"cells": cells, "pixels": terminal_geometry(assets, renderer, linux)}
        if linux:
            entry["copies"] = lines.count("PASS clipboard reflow 60 bytes")
            assert entry["copies"] == 2, client
            rows = [int(s.split()[-1]) for s in lines if s.startswith("Terminal first row ")]
            if rows:
                assert entry["pixels"]["firstRows"] == rows, client
                entry["copiedRows"] = rows
        elif client == "Electron":
            wheels = [json.loads(s.split(" ", 3)[3]) for s in lines if s.startswith("Terminal input ")]
            if wheels:
                assert len(wheels) == 3 and all(wheels), wheels
                entry["wheel"] = [[sum(dy for dy, _ in step), sum(tick for _, tick in step)] for step in wheels]
        elif client == "GPUI":
            selection = (folder / "logs" / "tools-reflow.log").read_text().splitlines()
            assert "PASS PTY reflow selection bytes 60" in selection
            entry["selectionChecks"] = selection.count("ok term_selected:60")
            assert entry["selectionChecks"] >= 3, selection[-1]
        result[client] = entry
    assert result["GPUI"]["cells"] == result["Electron"]["cells"]
    assert abs(result["GPUI"]["pixels"]["before"] - result["Electron"]["pixels"]["before"]) <= 2
    return result


def linux_report(folder, assets):
    """Keep 1x window captures separate from the 2x Mac run."""
    hashes = (folder / "binaries.sha256").read_text().splitlines()
    shots = {}
    drafts = {}
    tracks = {}
    race = {}
    install_bytes = {}
    size = viewport(folder)
    for scenario in ("layout", "settings", "resize", "chat", "race", "syntax", "setup", "accounts", "grid", "extensions"):
        sources = []
        for client in ("Electron", "GPUI"):
            path = folder / f"{scenario}-{client}"
            assert (path / "binaries.sha256").read_text().splitlines() == hashes
            log = (path / "run.log").read_text().splitlines()
            assert log[-1] == "PASS", path
            check_window(log, client, size)
            if scenario == "layout":
                drafts[client] = draft_position(path, client)
                for marker in ("title", "partial", "draft"):
                    assert any(s.startswith("PASS clipboard " + marker + " ") for s in log), path
            if scenario == "race":
                race[client] = race_end(path, client)
            if scenario == "chat":
                tracks[client] = terminal_track(path, client)
            if scenario == "extensions":
                for marker in ("chooser zip", "chooser folder", "extension installed"):
                    assert f"PASS {marker}" in log, (client, marker)
                assert log.count("PASS extension preview")==2, client
            if scenario == "setup" and "scene install-copy" in log:
                [length] = [int(s.split()[3]) for s in log if s.startswith("PASS clipboard install ")]
                install_bytes[client] = length
            if scenario == "syntax":
                for phase in ("change", "original"):
                    assert any(s.startswith(f"PASS saved code {phase} ") for s in log), (client, phase)
            sources.append([s.split()[1] for s in log if s.startswith("scene ")])
        assert sources[0] and sources[0] == sources[1], scenario
        for key in sources[0]:
            name = "term-fresh" if key == "term-workspace" else key
            assert name in SCENES and name not in BLOCKED and name not in shots, name
            files = [folder / f"{scenario}-Electron/linux-electron-{key}.png",
                     folder / f"{scenario}-GPUI/linux-{key}.png"]
            shots[name] = report_scene(name, folder, assets, linux_paths=files)
    rows = list(shots.values())
    if install_bytes:
        assert len(install_bytes) == 2 and install_bytes["GPUI"] == install_bytes["Electron"] > 0
    return dict(summary=statistics(rows), scenes=rows, viewport=size, installClipboard=install_bytes,
                terminal=terminal_receipts(folder, assets, True),
                accountFocus=account_focus(folder, hashes, size), raceEnd=race, draftPosition=drafts, terminalTrack=tracks,
                sha256=[line.split()[0] for line in hashes])


def review_label(report, name):
    """Name the visible difference without inferring its cause from the scores."""
    key = name.removeprefix("linux-")
    if key == "resources" or key.startswith("resource-"):
        return "实时进程与用量"
    if key == "count-rise":
        return "计数动画时刻"
    if key in ("account-reenter", "ax-return", "ax-task", "ax-create"):
        return "键盘焦点"
    if key in ("long-later", "long-reduced") and "history" in report:
        run = report["history"]["normal" if key == "long-later" else "reduced"]
        if run["electron"]["distance"]["43"] != run["native"]["distance"]["43"]:
            return "滚动落点"
    if key in ("bot-up", "term-scroll-images", "bot-older"):
        return "滚动落点"
    if key == "preview" and report["actions"].get("web", {}).get("electronMinus3"):
        return "页面加载状态"
    if key in ("term-deep", "term-deep-first", "term-deep-mid", "term-neighbor"):
        return "终端提示符和路径"
    if key in ("term-restored", "term-iip", "photo-expanded"):
        return "图像细节"
    if key.startswith("term-"):
        return "终端排版"
    if key in ("approval-details", "agent-registration", "agent-registered"):
        return "路径和换行"
    return "文字与布局"


def comparison_detail(report, name):
    """Show the associated measurement next to the pixels, without altering their score."""
    actions = report.get("actions", {})
    if name in ("count-rise", "count-reduced") and "counter" in actions:
        counts = actions["counter"]
        def pair(key):
            return "、".join(f"{counts[app][key]:g}%" for app in RENDERERS)
        return ("拖入待处理后，数量从 2 增至 3。等目标卡片出现，再等 95 ms 取图。"
                f"相对各自稳定后的画面，计数区变化为 Electron、GPUI 依次 {pair('after')}。"
                f"开启减少动态效果后拖回，变化为 {pair('reduced')}。两端取图时刻未逐帧同步。")
    if name == "again" and "lifecycle" in actions:
        v = actions["lifecycle"]
        return (f'两端各关窗重开 {v["reopens"]} 次。首次回到同一会话，核对 {v["draftLength"]} 字草稿，'
                '第二次从菜单进入工作区设置，重开后退出设置。检查了绑定菜单，未绑定设备。')
    if name in ("ax-create", "ax-return", "ax-racing", "ax-task") and "keyboard" in actions:
        k = actions["keyboard"]
        switch = "连按两次空格，焦点始终留在开关上。" if k["switchFocus"] else ""
        text = "两端均验证 Tab、Shift-Tab、回车、空格、Esc 和竞赛开关状态。" + switch
        if k["dialog"] and k["task"]:
            text += "关闭弹窗、退出会话后，两端焦点均回到原入口。"
        else:
            text += "关闭弹窗、退出会话后，GPUI 焦点均回到原入口。"
            if not k["dialog"]:
                text += "Electron 关闭弹窗后焦点未回到新建按钮。"
            if not k["task"]:
                text += "Electron 退出会话后焦点未回到任务链接。"
        if not k["axTopic"]:
            text += "Chromium 无障碍树未报告新建按钮的键盘焦点。"
        return text
    if name in ("long-later", "long-reduced", "long-code") and "history" in report:
        run = report["history"]["reduced" if name == "long-reduced" else "normal"]
        count = 8 if name == "long-code" else 43
        e, g = [run[k]["distance"][str(count)] for k in ("electron", "native")]
        return (f"从恢复的同一阅读点向下滚动 {count} 次，目标位移 {count*86:,} px。"
                f"Electron 移动 {e:,g} px，GPUI 移动 {g:,g} px，两端相差 {abs(e-g):g} px。")
    if name in ("ime-spelling", "ime-converted") and "ime" in actions:
        return (f'两端各测 {actions["ime"]["rounds"]} 次组词。Electron 通过 Chromium 输入协议，'
                f'GPUI 通过 AppKit。拼音标记的背景色有差异，未切换 Mac 系统输入法。')
    if name in ("stream-paused", "stream-resumed") and "stream" in actions:
        v = actions["stream"]
        return (f'两端使用同一条流式回复。第 {v["pause"]} 项暂停，再收到第 {v["final"]} 项和完成回执。'
                f'GPUI 的回复从 {v["bytes"][0]} 增至 {v["bytes"][1]} 字节。')
    if name in ("term-deep", "term-deep-first", "term-deep-mid", "term-neighbor"):
        return ("分栏后，Electron 在原面板保留两行相同的 shell 提示符，GPUI 显示一行。"
                "工作树目录名也不同。行列数另在真实 shell 中用 stty size 复核。")
    if name in ("term-half", "term-narrow", "term-one"):
        return ("同样的 shell、提示符与输入。请看分栏调整后提示符所在行、换行和光标。"
                "标题栏还包含各自临时工作树的路径。列数与输出复制单独校验。")
    if name in ("approval-details", "agent-registration", "agent-registered"):
        return "隔离运行产生的工作目录和部分标识符各不相同。路径长度和断行可以改变后续位置，按原图计分。"
    if name == "radar-launched" and "radar" in actions:
        return "筛选证据、归档再撤销，随后启动任务。两端分别回查 Core，均只创建一个关联话题、一个任务，且任务已经完成。"
    if name in ("bot-up", "bot-older", "bot-archive") and "botPages" in actions:
        b = actions["botPages"]
        e, g = b["after52"]["electron"], b["after52"]["native"]
        where = f"两端首行都是第 {g+1} 条" if e == g else f"窗口首行分别是第 {e+1} 和第 {g+1} 条"
        if "top" in b["after52"]:
            x, y = b["after52"]["top"]
            where += f"，距列表顶部 {x:g} 和 {y:g} px" if x != y else f"，距列表顶部均为 {x:g} px"
        return (f'从 {b["initial"]} 条向上翻，两端均加载到 {b["total"]} 条。'
                f'连续上滚 52 次后，{where}。再上滚 36 次，两端都到达列表顶部。')
    if name in ("bot-near", "bot-loaded", "bot-next-tick", "bot-reverse-tick") and "botAnchor" in actions:
        run = actions["botAnchor"]

        def path(key):
            return " → ".join(f"{v:g}" if v is not None else f"第 {run['firstNative'][i]+1} 条"
                              for i, v in enumerate(run[key]))

        return (f"单独复测上滚 51 次、确认已加载 68 条，再上滚一格、反向一格。"
                f"距列表顶部的读数依次为 Electron {path('electron')} px，GPUI {path('native')} px。")
    if name == "term-iip" and "termImages" in actions:
        v = actions["termImages"]
        return (f'PNG 和 JPEG 均可见。Electron 在终端图层采样 {v["electronSamples"]} 次，'
                f'GPUI 在独立截图中采样 {v["gpuiSamples"]} 次，均看到 GIF 的红蓝两帧。两端截图时刻未同步。')
    if name == "term-restored" and "terminalMedia" in report:
        a, b = [report["terminalMedia"][app]["restored"] for app in RENDERERS]
        return (f'将 256 × 288 的棋盘图压到一格，再用同一编号放大到 16 × 8 格。'
                f'取图内同一块 35 × 29 px 区域，灰度标准差分别为 {a["std"]} 和 {b["std"]}（0–255）。'
                + ("Electron 图块留白，GPUI 可见黑白纹理。" if a["std"] < 2 and b["std"] > 40 else ""))
    if name.removeprefix("linux-").startswith("term-wheel-"):
        target = report.get("linux", {}) if name.startswith("linux-") else report
        term = target.get("terminal", {})
        if term and all("firstRows" in sample["pixels"] for sample in term.values()):
            rows = "，".join(client + " " + " → ".join(map(str, sample["pixels"]["firstRows"]))
                            for client, sample in term.items())
            return "起点、上滚 1 次、累计 18 次、反向 18 次，窗口首行编号为 " + rows + "。"
    if name in ("term-scroll-images", "term-old-images") and "terminalMedia" in report:
        a, b = [report["terminalMedia"][app]["colors"] for app in RENDERERS]
        note = (f'上滚 20 次，在同一区域检测到的绿色像素，Electron 有 {a["scroll-images"]["green"]:,} 个，'
                f'GPUI 有 {b["scroll-images"]["green"]:,} 个。再上滚 32 次，分别有 '
                f'{a["old-images"]["green"]:,} 和 {b["old-images"]["green"]:,} 个。')
        wheel = actions.get("termImages", {}).get("wheel")
        if wheel:
            note += (f'前 20 次 GPUI 收到 {20*86:,} px，Electron 的 deltaY 绝对值合计 {abs(wheel["deltaY"]):,}，'
                     f'但 xterm 使用 wheelDeltaY，折合 {abs(wheel["wheelDeltaY"])/120:g} 格，每格 50 px。')
        return note
    if name == "account-reenter" and "account" in actions:
        result = "两端都打开了添加账号窗口。" if actions["account"]["electronOpened"] else (
            "GPUI 打开了添加账号窗口。Electron 仍在列表，随后点击添加按钮才打开。")
        return "在本次 Mac 自动化窗口中，移除账号后直接按回车。" + result
    if name in ("emoji-bottom", "emoji-last-picked") and "emoji" in actions:
        row = actions["emoji"]
        return (f'滚到该分类的第 {row["count"]:,} 项，点击末项后核对 Core，再恢复原图标。'
                f'可见高度分别为 {row["electronHeight"]} 和 {row["gpuiHeight"]:g} px，'
                f'列表总高为 {row["electronContent"]:,} 和 {row["gpuiContent"]:,} px。')
    if name in ("language-short", "language-end", "language-current", "language-first") and "languages" in actions:
        return (f'两端对照 1050 × 488 窗口。GPUI 在跳到尾项、循环到首项和连续切换语言时，'
                f'共 {actions["languages"]} 次核对当前选项完整可见。')
    if name == "image-panned" and "imageEdges" in actions:
        if isinstance(actions["imageEdges"], dict) and actions["imageEdges"]["wheelAndDrag"]:
            return "放大到 150%，两端各横向滚动 460 px 到最右，再反向回到最左。GPUI 还用鼠标拖动滚动条往返。每次距离目标均在 1 px 内。"
        return "放大到 150%，到达最右边再回到最左边。Electron 横向滚动，GPUI 拖动滚动条。两端距离目标均在 1 px 内。"
    if name == "photo-zoomed" and "photoEdges" in actions:
        return "放大到 200%，移动到右下角再回到左上角。两端均核对两个方向，距离目标均在 1 px 内。"
    if name == "chart-search" and "chart" in actions:
        v = actions["chart"]
        search = "仍显示" if v["electronSearch"] else "已关闭"
        chart = "保持展开" if v["electronExpanded"] else "已收起"
        gpui = ("搜索仍显示，图表已收起。GPUI 窗口缩到 1,050 px 时，两者重叠，原生图表暂停接收点击。"
                if v["gpuiSearch"] and not v["gpuiExpanded"] else "关闭搜索并保留展开的图表。")
        return ("先按 Esc 关闭搜索，两端均保留图表位置。重新打开搜索，再点右侧图表按钮。"
                f"Electron 搜索{search}，图表{chart}。GPUI {gpui}该操作发生在截图后。")
    if name == "preview" and actions.get("web", {}).get("electronMinus3"):
        return "同一条本地预览路径，Electron 显示加载错误（-3），GPUI 正常显示页面并核对标题和加载状态。两端仍能继续前进、后退与刷新。"
    if name == "linux-account-reenter":
        trials = report["linux"]["accountFocus"]["trials"]
        opened = [sum(x["result"] == "opened" for x in trials[app]) for app in ("Electron", "GPUI")]
        return (f"删除后再按回车，打开添加窗口的次数为 Electron {opened[0]}/{len(trials['Electron'])}，"
                f"GPUI {opened[1]}/{len(trials['GPUI'])}。这里展示首轮。")
    if name in ("linux-race-tick1", "linux-race-return"):
        stats = report["linux"]["raceEnd"]
        return "，".join(f"{app} 下滚一格 {v['first']} px，反向后与原图相差 {v['reverse']:g}%" for app, v in stats.items()) + "。"
    if name in ("linux-race-tick32", "linux-race-last"):
        race = report["linux"]["raceEnd"]
        changes = "，".join(f"{app} {stats['after']:g}%" for app, stats in race.items())
        return f"第 32 格的滚动位置单独计分。第 39 格后再滚 5 格，名单变化像素为 {changes}。"
    if name in report.get("draftGeometry", {}):
        draft = report["draftGeometry"][name]
        return (f"同一份 24 行草稿，两端都显示 {len(draft['native']['lines'])} 个完整行。"
                f"两端行高均为 19.5 px，字形上沿最大偏差 {draft['maxDelta']:g} px。")
    if name == "photo-expanded" and "photoGeometry" in report:
        a, b = [report["photoGeometry"][app] for app in RENDERERS]
        offset = max(abs(i-j) for i, j in zip(a["bounds"], b["bounds"], strict=True))
        return (f"图块边界最大偏差 {offset:g} px。相同区域内，细纹的边缘像素分别有 "
                f"{a['edges']:,} 和 {b['edges']:,} 个。")
    if name in ("resource-types", "resource-process") and "monitor" in report:
        a, b = [report["monitor"][app] for app in RENDERERS]
        return (f"展开后显示的进程行数为 Electron {len(a['centers'])} 行，GPUI {len(b['centers'])} 行。"
                f"每行实测增高 {a['rowHeight']:g} 和 {b['rowHeight']:g} px。")
    if name == "resources" or name.startswith("resource-"):
        return "显示当次运行的真实进程、CPU 和内存。测量窗口、进程数量和按用量排序的结果都会改变画面。"
    if name.startswith("topic-tray-narrow"):
        return "两端都保留横向滚动位置。GPUI 的「独立」「协作」保持单行，Electron 折为两行。"
    return ""


def comparison_html(data):
    combined = data["scenes"] + data.get("linux", {}).get("scenes", [])
    inline = [{k: v for k, v in r.items() if k != "sha256_rgb"} for r in combined]
    for row in inline:
        detail = comparison_detail(data, row["name"]) or ""
        if batch := data.get("incremental"):
            origin = "首轮增量" if row.get("capture") == batch["current"] else "沿用先前构建"
            if row.get("capture") in batch.get("patches", {}):
                origin = "补丁复测 " + row["capture"][:12]
            detail = f"{origin}　{detail}".rstrip()
        if detail:
            row["detail"] = detail
    contents = json.dumps(inline, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    html = (Path(__file__).with_name("compare.html")).read_text()
    assert html.count("/*DATA*/[]") == 1
    return html.replace("/*DATA*/[]", contents)


def history_checks(logs):
    def lines(case):
        return (logs / (case + ".log")).read_text().splitlines()

    def sample(rows, key):
        prefix = f"sample {key} "
        return next(json.loads(row[len(prefix):]) for row in rows if row.startswith(prefix))

    def travel(case):
        rows = lines(case)
        positions = {r[2]: float(r[3]) for row in rows if row.startswith("Scroll travel ")
                     for r in [row.split()]}
        counts = next([int(n) for n in row.split()[-2:]] for row in rows
                      if row.startswith("Prompts on restore and after scroll "))
        assert "8" in positions and "43" in positions
        run = dict(prompts=counts, distance=positions)
        if case.startswith("history-"):
            run["estimatedBytes"] = [sample(rows, "travel" + i)["loaded"] for i in ("0", "43")]
            assert sample(rows, "travel43")["later"]
        return run

    runs = {
        "normal": dict(electron=travel("reference-longHistory"), native=travel("history-default")),
        "reduced": dict(electron=travel("reference-longReduced"), native=travel("history-reduced")),
    }
    retry = lines("history-retry")
    for rows in (retry, lines("reference-retryPage")):
        assert "PASS retry the same page once" in rows
    a, b = (sample(retry, k) for k in ("before", "after"))
    assert a["anchor"][0] == b["anchor"][0] and a["prompts"] < b["prompts"]
    runs["retry"] = dict(drift=abs(b["anchor"][1] - a["anchor"][1]),
                         prompts=[a["prompts"], b["prompts"]])
    return runs


def history_markdown(runs):
    lines = [
        "", "### 长会话翻页与重试", "",
        "从 120 轮会话的末尾查找订单 001，关闭再重开。向下滚动 43 次，每次 86 像素。"
        "Electron 读取滚动容器的 scrollTop，GPUI 分段跟踪同一条可见消息的纵坐标，取重叠行位移的中位数再累加。"
        "两种测法都包含翻页中的位置修正。轮数分别数导航按钮和载入的用户消息，包含初始提问。",
        "", "| 动效 | 客户端 | 前 8 次，目标 688 px | 共 43 次，目标 3,698 px | 载入轮数 |",
        "| --- | --- | ---: | ---: | ---: |",
    ]
    for key, caption, scene in [("normal", "默认", "long-later"), ("reduced", "减少", "long-reduced")]:
        for app, client in [("electron", "Electron"), ("native", "GPUI")]:
            item = runs[key][app]
            start, end = item["prompts"]
            pos = item["distance"]
            lines.append(f"| [{caption}](compare.html#{scene}) | {client} | {pos['8']:g} | {pos['43']:g} | {start} → {end} |")
    before, after = runs["normal"]["native"]["estimatedBytes"]
    lines += [
        "", "还在同一位置[查找订单 018](compare.html#long-checkpoint)，单独检查确定位置上的排版。"
        "原始滚动和减少动效的结果均保留。"
        f"默认动效下，GPUI 载入的会话消息估算从 {before / 1024:.1f} KiB 增至 {after / 1024:.1f} KiB。"
        "估算不含字体、图片和渲染缓存，整机进程指标见[性能报告](performance.md)。",
        "", "另用本地代理让[第一次向后翻页](compare.html#page-retry)返回 HTTP 503。两端各发出两次请求，"
        "游标相同，点击[重试](compare.html#page-recovered)后都能继续读。"
        f"GPUI 首个可见事件保持不变，偏移变化 {runs['retry']['drift']:g} 像素。"
    ]
    return lines


def same_baseline(tests, refs):
    source = next(iter(refs.values()))["source"]
    for name, run in [*refs.items(), *tests.items()]:
        if run["source"] != source or run.get("core", source["core"]) != source["core"]:
            raise ValueError(f"Different source or runtime in {name}")
    return source


def batch_info(tests, previous, patch=None):
    patches = list(patch or [])
    if len(set(patches)) != len(patches) or previous in patches:
        raise ValueError("Each patch must identify a distinct capture")
    active = {t["capture"] for t in tests.values()} - {previous, *patches}
    if len(active) != 1:
        raise ValueError("Expected exactly one current release capture")
    current, = active
    reused = sorted(k for k, t in tests.items() if t["capture"] == previous)
    if not reused or not all(t["ok"] and t["profile"] == "release" for t in tests.values()):
        raise ValueError("Incremental reports require complete release results")
    prior = [k for k, t in tests.items() if k in reused or
             any(x["ok"] and x["capture"] == previous for x in t.get("previous", []))]
    latest = max(tests.values(), key=lambda t: t["started"])["capture"]
    ret = dict(current=current, latest=latest, previous=previous, reused=reused, priorCount=len(prior),
               updated=sorted(set(tests) - set(reused)))
    for digest in patches:
        cases = sorted(k for k, t in tests.items() if t["capture"] == digest)
        if not cases:
            raise ValueError(f"No matching patch cases for {digest}")
        ret.setdefault("patches", {})[digest] = cases
    return ret


def build(folder, output, workers, linux=None, previous=None, patch=None, refresh=False, controls=None, linux_patch=None):
    from PIL import Image

    tests = json.loads((folder / "checks.json").read_text())["tests"]
    refs = json.loads((folder / "references.json").read_text())
    source = same_baseline(tests, refs)
    if (folder / "performance.json").exists():
        assert json.loads((folder / "baseline.json").read_text()) == source
    el, gp = completed(folder)
    valid = el & gp - set(BLOCKED)
    unknown = valid - SCENES.keys()
    if unknown:
        raise ValueError(f"Register new pairs in ui_scenes.py: {sorted(unknown)}")
    for app in RENDERERS:
        missing = valid - screen_names(folder, app)
        if missing:
            raise ValueError(f"Missing {app} files: {sorted(missing)}")
    if not valid:
        raise ValueError("No completed pairs in " + str(folder))
    assets = output / "screens"
    assets.mkdir(parents=True, exist_ok=True)
    names = [s for s in SCENES if s in valid]
    retained = {}
    if refresh:
        # Reuse only verified local pairs with unchanged test and reference records.
        prior = json.loads((output / "ui-data.json").read_text())
        assert prior["source"] == source and prior["references"] == refs
        changed = {"long"}
        for key in tests.keys() | prior["tests"].keys():
            before, after = prior["tests"].get(key, {}), tests.get(key, {})
            if before != after:
                changed.update(before.get("screens", []))
                changed.update(after.get("screens", []))
        retained = {r["name"]: r for r in prior["scenes"]
                    if r["name"] not in changed and r["name"] in valid
                    and list(SCENES[r["name"]][2]) == r["box"]}
        print(f"New or changed pairs: {len(set(names) - retained.keys())}")
    with ThreadPoolExecutor(max_workers=workers) as pool:
        rows = list(pool.map(lambda n: retained.get(n) or report_scene(n, folder, assets), names))
    # Supplementary single-variable tests stay out of scores and filters.
    if controls:
        scenes = {r["name"]: r for r in rows}
        for name, app, folder_name, note in [
            ("long-later", "electron", "history", "仅在诊断窗口关闭 Chromium 自动滚动锚定。两端各滚 43 次，共 3,698 px。"),
            ("term-scroll-images", "native", "terminal", "只把 GPUI 输入改成 xterm 实际采用的步长。两端各滚 20 次，每次 50 px。"),
        ]:
            control = report_scene(name, folder, assets, control=(app, controls / folder_name))
            control.update(detail=note, renderer=app)
            scenes[name]["control"] = control
    groups = {key: statistics([r for r in rows if r["group"] == key])
              for key in dict.fromkeys(r["group"] for r in rows)}
    data = {
        "schema": 2,
        "base": source["commit"][:8], "source": source,
        "summary": statistics(rows), "groups": groups,
        "scenes": rows, "tests": tests, "references": refs,
        "missingNative": sorted(el - gp - set(BLOCKED)),
        "nativeOnly": sorted(gp - el - set(BLOCKED)),
        "excluded": {k: v for k, v in BLOCKED.items() if k in el or k in gp},
    }
    if previous:
        data["incremental"] = batch_info(tests, previous, patch)
        latest = {n: t["capture"] for t in sorted(tests.values(), key=lambda t: t["started"])
                  for n in t["screens"]}
        if "long" in valid:
            latest["long"] = (folder / "binaries.sha256").read_text().split()[0]
        for row in rows:
            row["capture"] = latest[row["name"]]
    data["workflows"] = workflows(tests)
    data["actions"] = action_checks(folder / "logs", tests, refs)
    if {"count-rise", "count-reduced", "git-drag-start", "git-drag", "git-back"} <= valid:
        data["actions"]["counter"] = counter_checks(assets)
    if {"long-later", "long-checkpoint", "long-reduced", "page-retry", "page-recovered"} <= valid:
        data["history"] = history_checks(folder / "logs")
    if all(tests.get("remote/" + k, {}).get("ok") for k in ["receipt", "retry", "mesh"]):
        data["remoteShots"] = native_crops(folder, assets, {
            "remote-spaces": (6, 125, 526, 576), "remote-mesh": (556, 127, 2012, 594),
        })
    if all(tests.get("preferences/" + k, {}).get("ok") for k in ["access", "languages"]):
        data["focusShots"] = native_crops(folder, assets, {
            "ax-create": (2092, 112, 2862, 226),
            "ax-return": (2092, 112, 2862, 226),
            "ax-task": (2100, 346, 2830, 724),
            "language-end": (1438, 0, 2048, 623),
            "language-first": (1438, 0, 2048, 623),
        })
    if "settings-short-projects" in valid and tests["preferences/short"]["ok"]:
        with Image.open(folder / "native-settings-short-tail.png") as im:
            assert im.size == (2100, 804)
            im.crop((452, 136, 848, 780)).save(assets / "nav-after.png")
        data["shortNav"] = {"nav-after": hashlib.sha256((assets / "nav-after.png").read_bytes()).hexdigest()}
    if "photo-expanded" in valid:
        data["photoGeometry"] = photo_geometry(assets)
    if TERMINAL_MEDIA <= valid:
        data["terminalMedia"] = terminal_media(assets)
    if set(DRAFT_SCENES) <= valid:
        data["draftGeometry"] = draft_geometry(assets)
    if PTY_SCENES <= valid:
        data["terminal"] = terminal_receipts(folder, assets)
    if set(MONITOR) <= valid:
        data["monitor"] = monitor_geometry(assets)
    if {"bot-summary", "bot-summary-return"} <= valid:
        data["returnToBot"] = bot_return(assets)
    if {"lookup-middle", "lookup-first", "lookup-last"} <= valid:
        data["fileFind"] = file_find(assets)
    if tests.get("preferences/composition", {}).get("ok"):
        data["appkit"] = json.loads((folder / "appkit-ime.json").read_text())
        data["retina"] = retina_proofs(folder, assets, IME_CROPS)
    if tests.get("bubble", {}).get("ok"):
        data.setdefault("retina", {}).update(retina_proofs(folder, assets, BUBBLE_CROPS))
        data["bubbles"] = {app: bubble_geometry(assets, app, cropped=True) for app in RENDERERS}
        for name, crop in bubble_crops(assets):
            crop.save(assets / f"{name}.png")
    if refresh and not linux and "linux" in prior:
        data["linux"] = prior["linux"]
    if linux:
        data["linux"] = linux_report(linux, assets)
        data["linux"]["source"] = reference_build(linux, data["source"])
        data["linux"]["interactions"] = interaction_checks(linux)
        wayland_shots(linux / "wayland/webclip", assets)
        if "wayland/composition" in data["linux"]["interactions"]:
            with Image.open(linux / "wayland/composition/ime-preedit.png") as im:
                im.crop((0, 98, 730, 240)).save(assets / "wayland-ime.png")
    if linux_patch:
        data["linuxPatches"] = []
        for root in linux_patch:
            hashes = [s.split()[0] for s in (root / "binaries.sha256").read_text().splitlines()]
            assert len(hashes) == 2 and all(len(s) == 64 for s in hashes), root
            cases = sorted(p.name for p in root.iterdir() if (p / "run.log").exists())
            assert cases, root
            checks = interaction_checks(root, only=cases)
            if "chart" in checks:
                assert "chart-live" in checks["chart"]["scenes"]
            data["linuxPatches"].append(dict(sha256=hashes, checks=checks))
    elif refresh and not linux and "linuxPatches" in prior:
        data["linuxPatches"] = prior["linuxPatches"]
    (output / "ui-data.json").write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    (output / "ui.md").write_text(md_report(data))
    (output / "compare.html").write_text(comparison_html(data))
    # Remove obsolete captures owned by this report. Leave the bubble crops intact.
    for app in RENDERERS:
        for name in SCENES:
            for ext in ("jpg", "webp"):
                if ext == "jpg" or name not in valid:
                    (assets / f"{app}-{name}.{ext}").unlink(missing_ok=True)
    print(json.dumps(data["summary"]))
    print("Missing native:", data["missingNative"])


def verify(output, workers, only=()):
    from PIL import Image
    import numpy as np
    from screen_metrics import check_syntax, measure

    data = json.loads((output / "ui-data.json").read_text())
    assert comparison_html(data) == (output / "compare.html").read_text()
    assert md_report(data) == (output / "ui.md").read_text()

    assert same_baseline(data["tests"], data["references"]) == data["source"]
    assert data["base"] == data["source"]["commit"][:8]
    assert workflows(data["tests"]) == data["workflows"]
    if batch := data.get("incremental"):
        patches = batch.get("patches", {})
        assert batch_info(data["tests"], batch["previous"], patches) == batch
        for r in data["scenes"]:
            assert r["capture"] in (batch["previous"], batch["current"], *patches)
    for group in ["remoteShots", "focusShots", "shortNav"]:
        for key, digest in data.get(group, {}).items():
            assert hashlib.sha256((output / "screens" / f"{key}.png").read_bytes()).hexdigest() == digest

    def check(row):
        name = row["name"]
        key = name.removeprefix("linux-").removeprefix("control-")
        assert key not in BLOCKED and key in SCENES, name
        assert list(SCENES[key][2]) == row["box"], name
        if control := row.get("control"):
            assert control["name"] == "control-" + name
            unchanged = "native" if control["renderer"] == "electron" else "electron"
            assert row["sha256_rgb"][unchanged] == control["sha256_rgb"][unchanged]
            check(control)
        images = []
        for app in RENDERERS:
            with Image.open(output / "screens" / f"{app}-{name}.webp") as image:
                assert image.size == WINDOWS.get(key, FULL[2:]) == tuple(row["size"]), name
                rgb = np.asarray(image.convert("RGB"))
            assert hashlib.sha256(rgb).hexdigest() == row["sha256_rgb"][app], name
            images.append(rgb.astype(np.int16))
        x, y, right, bottom = row["box"]
        check_syntax(name, images)
        assert measure(*images) == row["whole"], name
        for key, value in measure(*(a[y:bottom, x:right] for a in images)).items():
            assert value == row[key], (name, key)

    if "appkit" in data:
        stats = marked_text(data["appkit"])
        if "ime" in data["actions"]:
            assert stats["rounds"] == data["actions"]["ime"]["rounds"]
    if "counter" in data["actions"]:
        assert counter_checks(output / "screens") == data["actions"]["counter"]
    verify_proofs(output / "screens", data)
    if "linux" in data:
        pinyin(data["linux"]["interactions"]["composition"]["positions"])
        if "wayland/composition" in data["linux"]["interactions"]:
            pinyin(data["linux"]["interactions"]["wayland/composition"]["positions"], "preedit")
            with Image.open(output / "screens/wayland-ime.png") as im:
                assert im.size == (730, 142)
    if "bubbles" in data:
        for app, metrics in data["bubbles"].items():
            assert bubble_geometry(output / "screens", app, cropped=True) == metrics
        for name, crop in bubble_crops(output / "screens"):
            with Image.open(output / "screens" / f"{name}.png") as image:
                assert np.array_equal(image, crop), name
    if "photoGeometry" in data:
        assert photo_geometry(output / "screens") == data["photoGeometry"]
    if "terminalMedia" in data:
        assert terminal_media(output / "screens") == data["terminalMedia"]
    if "draftGeometry" in data:
        assert draft_geometry(output / "screens") == data["draftGeometry"]
    if "monitor" in data:
        assert monitor_geometry(output / "screens") == data["monitor"]
    if "returnToBot" in data:
        assert bot_return(output / "screens") == data["returnToBot"]
    if "fileFind" in data:
        assert file_find(output / "screens") == data["fileFind"]
    for platform in [data] + ([data["linux"]] if "linux" in data else []):
        if "terminal" in platform:
            for client, renderer in zip(("Electron", "GPUI"), RENDERERS):
                assert terminal_geometry(output / "screens", renderer, platform is not data) == platform["terminal"][client]["pixels"]
        with ThreadPoolExecutor(max_workers=workers) as pool:
            pairs = [r for r in platform["scenes"] if not only or r["name"] in only]
            list(pool.map(check, pairs))
        assert statistics(platform["scenes"]) == platform["summary"]
        print(len(pairs), "verified pairs")
    known = {r["name"] for p in (data, data.get("linux", {})) for r in p.get("scenes", [])}
    assert set(only) <= known


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, default=root / ".cala/qa/acceptance")
    parser.add_argument("--out", type=Path, default=default_out)
    parser.add_argument("--linux", type=Path, help="X11 layout run from linux-check.sh")
    parser.add_argument("--reuse-capture", help="SHA-256 of the previous release driver retained in checks.json")
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--verify", action="store_true")
    parser.add_argument("--only", nargs="+", help="Only check these changed image pairs")
    parser.add_argument("--patch-capture", action="append",
                        help="SHA-256 of a targeted follow-up build, repeat in build order")
    parser.add_argument("--linux-patch", type=Path, action="append", help="Unpacked Linux smoke checks, oldest first")
    parser.add_argument("--scroll-controls", type=Path, help="Optional isolated diagnostic captures, excluded from scores")
    parser.add_argument("--refresh", action="store_true", help="Reuse previously verified unchanged pairs")
    args = parser.parse_args()
    if args.verify:
        verify(args.out, args.workers, args.only or ())
    else:
        build(args.input, args.out, args.workers, args.linux, args.reuse_capture,
              args.patch_capture, args.refresh, args.scroll_controls, args.linux_patch)

