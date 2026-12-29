# Cala 前端

桌面客户端在 [Cala GPUI](../crates/cala-desktop/README.md) 开发。本目录维护 Core 内嵌的 `/app`、前端共用逻辑和 GPUI 所需资源。iOS App 从安装包加载自己的页面。两端都连接真实 Core。

## 页面归属

| 目录 | 职责 |
| --- | --- |
| `src/desktop/` | Core 的 `/app` 页面、布局、快捷键和 Setup |
| `src/ios/` | iOS 页面和布局、底部导航、手势、软键盘、首次配对 |
| `src/shared/` | 按业务划分的状态、操作和复用组件，如消息流、审批卡、搜索结果 |
| `src/ui/` | 通用控件和交互基础能力 |
| `src/api/` | Core 通信、配对凭证、离线数据和宿主能力 |

新增页面时，在各端目录内组合通用组件，页面样式放在同一目录。两端需要不同工具栏或交互时，由各自的页面传入组件和回调。共用层不接收客户端类型，也不根据窗口宽度切换页面。连接权限和系统能力由 `api` 提供，例如已配对的桌面浏览器也受设备令牌权限限制。

`build.mjs` 分别以 `src/desktop/App.tsx` 和 `src/ios/App.tsx` 为入口，只打包当前平台的页面、样式和共用依赖。iOS 语义色由 UIKit 提供。`calaMobile` 是原生桥的名字，`cala.mobile.*` 是已有配对和缓存的存储键。保留这些名称可延续老版本的连接与草稿。

- `npm --prefix desktop run typecheck` 检查整个前端，再分别检查桌面和 iOS 入口，确保两端都能独立通过类型检查。
- `npm --prefix desktop test` 检查页面依赖方向、平台判断和样式边界。

## 运行

在仓库根目录执行 `npm ci --ignore-scripts --prefix desktop` 准备资源。参见[开发指南](../crates/cala-desktop/README.md)和[交付与实测](../docs/desktop-gpui/README.md)。

- `npm --prefix desktop run build` 分别构建桌面和 iOS。
- `npm --prefix desktop run build:desktop` 生成 Core 嵌入的 `desktop/dist/index.html`。
- `npm --prefix desktop run build:ios` 生成 Xcode 使用的 `ios/Resources/index.html`。参见 [iOS 构建与配对](../ios/README.md)。
- `npm --prefix desktop start` 构建并启动 GPUI，默认连接本机 Core。
- 在浏览器打开 `http://127.0.0.1:4318/app`，用设备配对码连接 Core。

### macOS 开发启动

在要运行的工作区根目录执行。首次安装依赖用 `npm ci --ignore-scripts --prefix desktop`。日常更新在主工作区执行，可用 `git worktree list` 核对位置。使用仓库启动器，避免临时拼接 `launchctl`、`open` 或按进程名批量结束实例。

| 命令 | 行为 |
| --- | --- |
| `./scripts/cala-dev start` | 构建并启动，已运行时复用实例 |
| `./scripts/cala-dev restart` | 先构建桌面和 Core，成功后立即重启两者，Core 自动恢复运行中的会话 |
| `./scripts/cala-dev status` | 只读查看当前工作区的 GPUI 和 Core 进程号 |

启动器保留终端的工具路径，补齐 Homebrew、用户工具和 Cargo 目录。从 Cala 会话里重启时，独立进程直接接手，无需等待会话空闲。恢复后先查看 `status` 和数据目录（默认 `~/.cala`）的 `dev.log`、`core.log`，避免重复重启。若出现 `Could not start Agent process`，核对 Agent 及其运行时的安装路径。

其他工作树用独立目录和端口测试。运行 `python3 scripts/smoke_dev.py` 会自动创建临时实例，验证重复启动、运行中重启和会话延续，并清理测试进程。

## 共用实现

- `workspace-routes.cjs`：前端共用的业务 API 路由表。
- `remote-operation.cjs`：两端共用的远端操作标识与结果确认。
- `src/api/workspace.ts`：组件通过配对连接访问 Core 的数据入口。
- `src/api/setup.ts`：确认配对连接，记录当前浏览器的配置进度。
- `src/desktop/setup`：工具和模型来源设置。

桌面沿用 Quiet Tide 材质，iOS 使用系统分组底色和语义色。Session 记录、审批、统计与关联来源均来自 Core，草稿和界面偏好可保存在客户端。

## 界面语言

组件用 `appearance.t` 或 `uiText`，GPUI 构建时读取同一套词条。新增文案放入 `src/i18n/locales` 下的七份词典，包含提示、错误和无障碍标签。动态值用命名占位符，保留用户内容、模型名称与外部工具原文。

`npm --prefix desktop test` 校验词条、占位符和界面内的文案。修改后先构建前端，再执行 `cargo build -p cala-core`，让 Core 内嵌最新的桌面页面。

## 验证

用 `bash scripts/desktop/dev.sh list` 列出当前平台支持的场景，再运行 `bash scripts/desktop/dev.sh ui side` 等指定用例。用 `npm --prefix desktop test` 检查前端。装好 Chrome 和 `crates/cala-core/browser` 的依赖后，可运行 `node --test desktop/tests/*.browser.cjs`。iOS 的触控、导航、配色、软键盘与缓存恢复由 [CalaUITests](../ios/UITests/WorkspaceTests.swift) 在模拟器上验证。

旧版跨端脚本 `smoke_workspace_ui.cjs` 和 `smoke_race_ui.cjs` 依赖 Electron，仅在 `electron-before-gpui` 独立检出中复现。运行 `python3 scripts/smoke_races.py` 检查工作区隔离、子任务竞赛、冲突和重开。
