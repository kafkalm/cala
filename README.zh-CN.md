<img src="assets/desktop/cala.png" width="48" height="48" alt="Cala" />

# Cala

[English](README.md)

只跑一个 coding agent 很顺手。一旦围绕同一个需求并行开上三四个，精力很快会耗在来回确认哪条还在跑、哪条早就停在授权或提问上。

Cala 是一个桌面工作台，直接使用本机已登录的 Codex、Claude Code、OpenCode 和 Antigravity。

![Cala 工作台](docs/readme/workspace-zh-CN.png)

## 工作方式

在 Cala 里，每个项目按主题组织，每个主题可以拆成多个并行任务，每个任务都有自己的会话。看板把主题分到 **工作中**、**需要你**、**已完成** 三栏。

比如新建一个「结账改动」主题，同时让 Claude Code 修 webhook，Codex 调购物车页面，OpenCode 补测试。如果 Claude Code 停下来等你批准一条命令，这个主题就会出现在 **需要你**。你可以点进去回复，另外两个 Agent 继续干活。涉及前端改动时，可以直接在任务里查看运行中的网页预览。

你也可以配对其他执行机。把任务留在家里 Mac mini 上继续跑，出门用笔记本随时看进度、点授权。关掉 Cala 窗口不会中断任务，只要执行机和 Core 保持在线，任务就能继续运行。

## Cala Bot

点顶栏的海鹦，或在桌面按 **⇧⌘K**（Windows 和 Linux 用 **Ctrl+Shift+K**）。试着先发「整理本周的改动」，再发「打开结账项目的 Radar」。两件事可以同时进行。进度在原消息下更新，结果按完成顺序回到同一条对话。

点任务名可以单独补充要求或停止。打开 Topic 时，管家可以留在侧栏，审批仍在原会话里完成。点右上角的设置可以管理记忆和选择 Agent。打开概览可找回文件、查看决策和安排定时任务。定时任务由运行中的 Core 执行。

## 快速上手

桌面浏览器打开 Core 的 `/app`，iPhone 打开 [Cala iOS App](ios/README.md)。首次连接时，输入桌面端生成的配对码。

从源码运行需要 macOS 或 Linux、稳定版 Rust、Node.js 22.12 或更高版本，以及至少一个已登录的 CLI。在仓库根目录构建 Core。

```bash
cargo build --locked -p cala-core
```

安装依赖并启动桌面端。桌面端会连接已有的 Core，或在本机自动启动 Core。关闭窗口后 Core 仍会运行。

```bash
npm --prefix desktop ci
npm --prefix desktop start
```

## 文档

- [Cala CLI 与内置 Skill](docs/cli.md)
- [Agent 配置](docs/agents.md)
- [飞书和 Lark 接入](docs/connectors/feishu-setup.md)
- [API 文档](docs/api.md)
