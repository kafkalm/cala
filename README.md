<div align="right"><sub><strong>English</strong> · <a href="README.zh-CN.md" lang="zh-CN">简体中文</a></sub></div>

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

<p align="center"><strong>Give your agents an idea. Go surfing.</strong></p>
<p align="center">
  <a href="#quick-start"><strong>Quick start</strong></a> · <a href="ios/README.md">iOS</a> · <a href="docs/remote-pairing.md">Remote access</a> · <a href="docs/cli.md">CLI</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/readme/board-en-dark.png">
    <img src="docs/readme/board-en.png" width="100%" alt="The desktop board groups topics by Needs You, Working, and Done. The iPhone shows the same two requests and two pending changes.">
  </picture>
</p>

<details>
  <summary>Light / Dark</summary>

  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/readme/board-en.png">
    <img src="docs/readme/board-en-dark.png" width="100%" alt="The same desktop board and iPhone activity in the other theme.">
  </picture>
</details>

- **Remote by default** — Start a task in Feishu or Slack, review plans and code on your desktop, and check progress or approve requests from your phone.
- **Kanban-based** — Cala organizes your work around a board so you have less to keep in your head.
- **Proactivity** — Cala can monitor user feedback across GitHub, email, and other channels to spot issues worth investigating.
- **Agentic** — Cala Bot knows Cala inside out. Ask away and let it take care of the details.

Cala is open source and works with [21 built-in coding agents](docs/agents.md), including Codex, Claude Code, OpenCode, Antigravity, GitHub Copilot, Grok Build, Kimi Code, Qwen Code, TRAE CLI, WorkBuddy Code, and Hermes Agent. You can also [register ACP agents](docs/agents.md#registering-an-acp-agent) from the registry or a local command.

## Working in Cala

<table>
<tr>
  <td width="50%" valign="middle">
    <h3>Multi-agent collaboration</h3>
    <p>Run agents in parallel on one Topic card. Split the work yourself or let a Commander assign tasks and review results.</p>
    <p>Expand the card to follow each session. The Commander can send revisions back to the original agent.</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/team-en-dark.png">
      <img src="docs/readme/team-en.png" width="310" alt="The expanded Restore tabs card shows all three Codex tasks complete and the changes ready to merge into main.">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>Radar turns feedback into tasks</h3>
    <p><a href="docs/api.md#project-radar">Radar</a> groups related reports from GitHub, email, Feishu, and Reddit, preserving each message and its source.</p>
    <p>Review the reports and select <strong>Start Topic</strong> to have an agent investigate, or let agents pick up new issues automatically.</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/radar-en-dark.png">
      <img src="docs/readme/radar-en.png" width="340" alt="Two reports of a login failure from separate sources with a Start Topic action">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>Race multiple agents</h3>
    <p>Give agents or teams the same bug. Each tries a fix in a separate workspace. Review the code and test results before picking one.</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/race-en-dark.png">
      <img src="docs/readme/race-en.png" width="310" alt="Three of five terminal layouts are ready to review">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>See what’s left to merge</h3>
    <p>Pending merge shows completed topics across your space with uncommitted changes, unpushed commits, or unmerged branches. Select one to reopen the original session.</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/merge-en-dark.png">
      <img src="docs/readme/merge-en.png" width="100%" alt="Cala has changes ready to merge into main. Checkout has uncommitted changes.">
    </picture>
  </td>
</tr>
<tr>
  <td width="50%" valign="middle">
    <h3>Schedule work with Cala Bot</h3>
    <p>Ask the puffin for a list of unmerged changes every Friday. Start another job in the same chat and follow each one as it runs.</p>
  </td>
  <td width="50%" align="center" valign="middle">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/readme/bot-en-dark.png">
      <img src="docs/readme/bot-en.png" width="100%" alt="Drafting a weekly report request in Cala Bot">
    </picture>
  </td>
</tr>
</table>

## Quick start

For native desktop development, start with [Cala GPUI](crates/cala-desktop/README.md). With the [platform build tools](scripts/desktop/README.md#构建), stable Rust and Node.js 22.13 or later, run the following from the repository root.

```sh
npm ci --ignore-scripts --prefix desktop
bash scripts/desktop/dev.sh run
```

### Electron

On macOS or Linux, install stable Rust, Node.js 22.12 or later, and npm. Run these commands from the repository root to launch the desktop app.

```sh
npm --prefix desktop ci
npm --prefix desktop run build:desktop
cargo build --locked -p cala-core
npm --prefix desktop start
```

On first launch, [set up an agent](docs/agents.md). Press <kbd>⌘ K</kbd> or <kbd>Ctrl K</kbd> and type what you want to do. If you don’t have a project yet, start in **Inspiration**.

The desktop app connects to Cala Core or starts it automatically. Closing the window leaves tasks running as long as Core and the machines running the agents stay online.

### Connect another device

Open **Settings → Devices → Pairing code** on the host computer. The eight-digit code expires in five minutes.

- **Browser** — Open the [local workspace](http://127.0.0.1:4318/app) on the same computer and enter the code.
- **iPhone** — [Build and install the iOS app](ios/README.md), tap **Connect computer**, and enter the code. Your phone must be able to reach the host.
- **Another computer** — Enter the code under **Settings → Devices → Add device** or [connect over SSH](docs/remote-pairing.md). For a headless host, see [Core and CLI releases](docs/core-release.md).

If the host can’t generate a code, choose **Copy link**. On another computer, select **Add device → Pair via link**. On iPhone, paste the link into the code field. The link expires after five minutes and works offline on the same LAN.

For access from another network, open **Settings → Devices → Remote access → Add route** on the host. [Configure HTTPS, Relay, or both](docs/remote-pairing.md), then pair your devices again.

## Development and integrations

- [Desktop and iOS development](desktop/README.md) · [Mobile features](docs/mobile-features.md)
- [CLI and built-in skill](docs/cli.md) · [HTTP API](docs/api.md)
- [Self-host Cala Pair and Cala Relay](docs/self-hosting.md)
- [Feishu and Lark](docs/connectors/feishu-setup.md) · [Slack connector](connectors/slack/)

[MIT License](LICENSE)
