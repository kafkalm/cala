<div align="right"><sub><a href="README.md" lang="en">English</a> · <strong>简体中文</strong></sub></div>

<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/desktop/cala.png">
    <img src="assets/desktop/cala-light.png" width="60" height="60" valign="middle" alt="">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/readme/wordmark-dark.svg">
    <img src="assets/shared/brand/cala-wordmark.inline.svg" width="94" height="60" valign="middle" alt="Cala">
  </picture>
</h1>

<p align="center"><strong>把想法交给 Agent，去冲浪吧。</strong></p>
<p align="center">
  <a href="#快速开始"><strong>快速开始</strong></a> · <a href="ios/README.md">iOS</a> · <a href="docs/remote-pairing.md">远程连接</a> · <a href="docs/cli.md">CLI</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/readme/board-zh-CN-dark.png">
    <img src="docs/readme/board-zh-CN.png" width="100%" alt="桌面看板分为「需要你」「工作中」「已完成」三列。iPhone 同步显示两项待处理请求和两项待合入改动。">
  </picture>
</p>

<details>
  <summary>Light / Dark</summary>

  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/readme/board-zh-CN.png">
    <img src="docs/readme/board-zh-CN-dark.png" width="100%" alt="另一种外观下的同一张桌面看板和 iPhone 动态页。">
  </picture>
</details>

- **跨端协作** — 在飞书或 Slack 里发起任务，在电脑上细看方案和代码，出门后用手机查看进度、处理审批。
- **以看板为核心** — Cala 以看板为核心信息载体，尽其所能减少用户的心智负担。
- **主动发现问题** — Cala 可以主动收集来自 GitHub、邮件等渠道的用户反馈，找出值得跟进的问题。
- **内置智能助手** — Cala Bot 掌握 Cala 的一切功能，尽管问它，享受它的服务。

Cala 是一个开源工作台，支持 Codex、Claude Code、OpenCode、Antigravity、GitHub Copilot、Grok Build、Kimi Code、Qwen Code、TRAE CLI、WorkBuddy Code、Hermes Agent 等 [21 个内置编程 Agent](docs/agents.md)。也可以从[注册表或本地命令添加 ACP Agent](docs/cli.md#注册-acp-agent)。

## 在 Cala 里工作

<table>
<tr>
  <td width="50%" valign="middle">
    <h3>多 Agent 协作</h3>
    <p>多个 Agent 可以在同一张 Topic 卡片下并行工作。你可以自己分工，也可以让指挥 Agent 分派任务、检查结果。</p>
    <p>展开卡片就能看到每个任务的进度。需要返工时，指挥 Agent 会让原来的 Agent 在同一段会话里继续修改。</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/team-zh-CN-dark.png">
      <img src="docs/readme/team-zh-CN.png" width="310" alt="展开「恢复工具标签页」卡片，三个 Codex 子任务均已完成，改动等待合入 main。">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>雷达 · 从用户反馈到任务</h3>
    <p><a href="docs/api.md#project-radar">雷达</a>持续收集 GitHub、邮件、飞书群和 Reddit 等渠道的反馈，按问题归类，保留每条原文和来源。</p>
    <p>看完原文，点「启动 Topic」让 Agent 排查问题。也可以开启「自动启动 Topic」，让 Agent 主动跟进新发现的问题。</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/radar-zh-CN-dark.png">
      <img src="docs/readme/radar-zh-CN.png" width="340" alt="雷达将用户群和应用内反馈的两条闪退报告合并，保留原文和启动 Topic 入口">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>竞赛 · 比较多个方案</h3>
    <p>开启「竞赛」，让几个 Agent 或团队在独立工作区各做一版。看完代码和测试结果，再选出最合适的方案。</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/race-zh-CN-dark.png">
      <img src="docs/readme/race-zh-CN.png" width="310" alt="五个终端布局方案，三个已完成，两个还在运行">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>查看待合入的改动</h3>
    <p>「待合入」汇总当前空间里已完成的 Topic，标出还没提交、推送或合入的改动。点一项就能回到原会话。</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/merge-zh-CN-dark.png">
      <img src="docs/readme/merge-zh-CN.png" width="100%" alt="Cala 的改动等待合入 main，Checkout 的改动尚未提交。">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>把例行工作交给 Cala Bot</h3>
    <p>点顶栏的海鹦，让它每周五整理一份未合入清单。你可以在同一段对话里安排多件事，分别查看进度和结果。</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/bot-zh-CN-dark.png">
      <img src="docs/readme/bot-zh-CN.png" width="100%" alt="在 Cala Bot 的输入框里安排每周五的汇总">
    </picture>
  </td>
</tr>
</table>

## 快速开始

桌面新功能优先使用 [GPUI](crates/cala-desktop/README.md)。安装[平台构建工具](scripts/desktop/README.md#构建)、稳定版 Rust 和 Node.js 22.13 或更高版本后，从仓库根目录运行。

```sh
npm ci --ignore-scripts --prefix desktop
bash scripts/desktop/dev.sh run
```

### Electron

在 macOS 或 Linux 上安装稳定版 Rust、Node.js 22.12 或更高版本以及 npm，然后从仓库根目录启动桌面 App。

```sh
npm --prefix desktop ci
npm --prefix desktop run build:desktop
cargo build --locked -p cala-core
npm --prefix desktop start
```

首次启动时，[配置一个 Agent](docs/agents.md)，然后按 <kbd>⌘ K</kbd> 或 <kbd>Ctrl K</kbd> 输入你想做的事。还没有项目也可以从「灵感」开始。

桌面 App 会自动连接或启动 Cala Core。关掉窗口后，只要 Core 和执行机在线，任务就会继续运行。

### 连接其他设备

在桌面端打开「设置 → 设备 → 配对码」，生成 8 位码。配对码 5 分钟内有效。

- **浏览器**　在同一台电脑打开 [本机工作区](http://127.0.0.1:4318/app)，输入配对码。
- **iPhone**　[构建并安装 iOS App](ios/README.md)，点「连接电脑」，输入配对码。手机需要能访问运行 Core 的电脑。
- **另一台电脑**　在「设置 → 设备 → 添加设备」输入配对码，或[通过 SSH 连接](docs/remote-pairing.md)。仅部署执行机可使用 [Core 和 CLI 发布包](docs/core-release.md)。

如果无法生成配对码，点「复制链接」。另一台电脑选择「添加设备 → 通过链接配对」，iPhone 在配对码框长按粘贴。邀请链接 5 分钟内有效，同一局域网内离线也能配对。

需要从外网访问时，在被访问电脑的「设置 → 设备 → 外网访问 → 添加线路」中[配置自建 HTTPS 或 Relay](docs/remote-pairing.md)。两种线路可以同时使用。配置后请重新配对。

## 开发与集成

- [桌面与 iOS 开发](desktop/README.md) · [移动端功能](docs/mobile-features.md)
- [命令行与内置 Skill](docs/cli.md) · [HTTP API](docs/api.md)
- [自建 Cala Pair 和 Cala Relay](docs/self-hosting.md)
- [飞书和 Lark](docs/connectors/feishu-setup.md) · [Slack 连接器](connectors/slack/)

[MIT 许可证](LICENSE)
