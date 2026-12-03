<img src="desktop/assets/cala.png" width="48" height="48" alt="Cala" />

# Cala

[English](README.md)

只跑一个 coding agent 很顺手。一旦围绕同一个需求并行开上三四个，精力很快会耗在来回确认哪条还在跑、哪条早就停在授权或提问上。

Cala 是一个桌面工作台，直接使用本机已登录的 Codex、Claude Code、OpenCode 和 Antigravity。

![Cala 工作台](docs/readme/workspace-zh-CN.png)

## 工作方式

在 Cala 里，每个项目按主题组织，每个主题可以拆成多个并行任务，每个任务都有自己的会话。看板把主题分到 **工作中**、**需要你**、**已完成** 三栏。

比如新建一个「结账改动」主题，同时让 Claude Code 修 webhook，Codex 调购物车页面，OpenCode 补测试。如果 Claude Code 停下来等你批准一条命令，这个主题就会出现在 **需要你**。你可以点进去回复，另外两个 Agent 继续干活。涉及前端改动时，可以直接在任务里查看运行中的网页预览。

你也可以配对其他执行机。把任务留在家里 Mac mini 上继续跑，出门用笔记本随时看进度、点授权。关掉 Cala 窗口不会中断任务，只要执行机和 Core 保持在线，任务就能继续运行。

## 快速上手

想先看界面可以直接在本地打开 [docs/design/workspace/preview.html](docs/design/workspace/preview.html)，内置示例数据，无需账号。

用于真实项目需要 macOS 或 Linux、稳定版 Rust、Node.js 22.12 或更高版本，以及至少一个已登录的 CLI。在仓库根目录的第一个终端启动 Core。

```bash
cargo run --locked -p cala-core
```

在第二个终端安装依赖并启动桌面端。

```bash
npm --prefix desktop ci
npm --prefix desktop start
```

## 文档

- [Agent 配置](docs/agents.md)
- [飞书接入](docs/connectors/feishu-setup.md)
- [API 文档](docs/api.md)
