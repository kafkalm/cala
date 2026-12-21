<img src="assets/desktop/cala.png" width="48" height="48" alt="Cala" />

# Cala

[中文](README.zh-CN.md)

Running one coding agent is straightforward. Running three on the same feature usually means losing track of which one stalled on a permission prompt or a question twenty minutes ago.

Cala is a desktop workbench that uses the Codex, Claude Code, OpenCode, and Antigravity CLIs already signed in on your machine.

![Cala workspace](docs/readme/workspace-en.png)

## How Cala works

A project breaks into topics, and each topic splits into parallel tasks with their own continuous sessions. The board groups topics under **Working**, **Needs You**, or **Done**.

Say you open a Checkout topic with a webhook fix in Claude Code, a cart layout pass in Codex, and test updates in OpenCode. When Claude Code pauses for a command approval or a schema question, the topic surfaces in **Needs You**. Open it to answer while the other agents keep working. For UI changes, you can inspect the running web preview right from the task.

You can also pair additional execution machines. Leave tasks running on a Mac mini at home, check in from your laptop, and close the Cala window whenever you want. Work keeps running as long as Core and the execution machine stay online.

## Cala Bot

Click the puffin in the top bar or press **Shift+Command+K** on desktop (**Ctrl+Shift+K** on Windows and Linux). Ask for a weekly summary, then ask to open Radar for Checkout. Both requests can run at once. Progress stays under each request and results arrive in the same chat as they finish.

Click a task name to add instructions or stop just that task. Keep the Bot in the sidebar while you work in a topic and review approvals in the original session. Use Settings in the upper right to manage memory or choose an agent. Open Overview to find tasks, deliveries and schedules. Scheduled work runs on Core while it is online.

## Quick start

Open `/app` on a running Core for the desktop workspace. On iPhone, open the [Cala iOS app](ios/README.md). Enter a pairing code from the desktop app.

To use your own projects, you need macOS or Linux, stable Rust, Node.js 22.12 or newer, and at least one signed-in CLI. From the repository root, build Core once.

```bash
cargo build --locked -p cala-core
```

Start the desktop app. It connects to Core if it is already running, or starts it automatically. Core keeps running when the window closes.

```bash
npm --prefix desktop ci
npm --prefix desktop start
```

## Docs

- [Cala CLI and built-in agent skill](docs/cli.md)
- [Agent setup](docs/agents.md)
- [Feishu and Lark connector](docs/connectors/feishu-setup.md)
- [API reference](docs/api.md)
