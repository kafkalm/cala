# Cala 客户端与共用资源

[桌面端](../crates/cala-desktop/README.md)用 Rust 和 GPUI 绘制。本目录保留 iOS 包内页面、共用资源和桌面启动命令。Core 可以单独编译和运行。浏览器工作区已移除。

| 目录或文件 | 职责 |
| --- | --- |
| `src/ios/` | iOS 页面、触控、导航、软键盘与首次配对 |
| `src/shared/`、`src/ui/` | 页面复用的业务组件、状态、操作和基础控件 |
| `src/api/` | 通过 iOS 原生桥连接 Core，管理当前设备的缓存 |
| `workspace-routes.cjs`、`remote-operation.cjs` | 业务请求路由和远端写操作回执 |
| `src/i18n/`、`emoji-data.cjs`、`src/shared/session/terminalThemes.ts` | GPUI 构建也读取的译文、表情和终端色表 |

iOS 的 WKWebView 从 App 包内加载页面。Swift 负责配对凭据、网络和系统能力。`calaMobile` 是桥接名称，`cala.mobile.*` 是已有配对、草稿和缓存使用的键。变更时保留旧数据的读取路径。历史、审批和统计由 Core 管理，详见[数据归属评审](../docs/desktop-gpui/ownership.md)。

## 运行

在仓库根目录执行 `npm ci --ignore-scripts --prefix desktop` 安装依赖。

- `npm --prefix desktop run build:ios` 与 `npm --prefix desktop run build` 都生成 [Xcode 使用的资源](../ios/README.md)，包括 `ios/Resources/index.html` 和 `pairing.js`。
- `npm --prefix desktop start` 构建并启动 GPUI，默认连接本机 Core。桌面安装包还携带本地 Mermaid 渲染资源和 Core 按需调用的浏览器工具。

### macOS 开发启动

在要运行的工作区根目录执行。首次安装依赖用 `npm ci --ignore-scripts --prefix desktop`。日常更新在主工作区执行，可用 `git worktree list` 核对位置。使用仓库启动器，避免临时拼接 `launchctl`、`open` 或按进程名批量结束实例。

| 命令 | 行为 |
| --- | --- |
| `./scripts/cala-dev start` | 构建并启动，已运行时复用实例 |
| `./scripts/cala-dev restart` | 先构建桌面和 Core，成功后立即重启两者，Core 自动恢复运行中的会话 |
| `./scripts/cala-dev status` | 只读查看当前工作区的 GPUI 和 Core 进程号 |

日常目录 `~/.cala` 默认以 release 构建桌面和 Core，隔离目录默认使用 debug。需要调试时运行 `PROFILE=debug ./scripts/cala-dev restart`，再运行 `./scripts/cala-dev restart` 切回日常版本。`start` 会复用已运行的实例。

启动器保留终端的工具路径，补齐 Homebrew、用户工具和 Cargo 目录。从 Cala 会话里重启时，独立进程直接接手，无需等待会话空闲。恢复后先查看 `status` 和数据目录（默认 `~/.cala`）的 `dev.log`、`core.log`，避免重复重启。若出现 `Could not start Agent process`，核对 Agent 及其运行时的安装路径。

其他工作树用独立目录和端口测试。运行 `python3 scripts/smoke_dev.py` 会自动创建临时实例，验证重复启动、运行中重启和会话延续，并清理测试进程。

## 界面语言

组件用 `appearance.t` 或 `uiText`，GPUI 构建时读取同一套词条。新增文案放入 `src/i18n/locales` 下的七份词典，包含提示、错误和无障碍标签。动态值用命名占位符，保留用户内容、模型名称与外部工具原文。

## 验证

- `npm --prefix desktop run typecheck` 和 `npm --prefix desktop test` 检查类型、页面依赖、词条和业务逻辑。
- `bash scripts/desktop/dev.sh list` 列出 GPUI 场景。用 `bash scripts/desktop/dev.sh ui side` 验证侧聊。
- 装好 Chrome 和 `crates/cala-core/browser` 的依赖后，用 `node --test desktop/tests/*.browser.cjs` 检查页面行为。构建调试版 Core 和 iOS 资源后，用 `node scripts/smoke_side_ui.cjs` 验证两台配对设备的记录与草稿。
- 在专用模拟器上用 [CalaUITests](../ios/UITests/WorkspaceTests.swift) 验证配对、触控、导航、软键盘与缓存恢复。详见 [iOS 隔离验收](../ios/README.md#隔离验收)。
