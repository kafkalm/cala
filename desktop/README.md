# Cala 前端

Electron 和浏览器共用 `src/App.tsx`、组件与构建产物，均连接真实 Core。禁止维护预览专属页面、假数据或模拟操作。

## 运行

- `npm --prefix desktop run build`：生成共用页面（当前产物路径为 `docs/design/workspace/preview.html`）。
- `npm --prefix desktop start`：启动 Electron，通过 IPC 连接 Core。
- 启动 Core 后打开 `http://127.0.0.1:4318/app`：浏览器使用设备邀请码连接同一个 Core。手机入口 `/mobile` 复用同一页面。
- 未连接时显示连接入口；请求失败时显示错误，不回退到示例数据。不要通过 `file://` 打开页面代替连接 Core。

## 共用实现

- `workspace-routes.cjs`：两端唯一的业务 API 路由表。
- `remote-operation.cjs`：两端共用的远端操作标识与结果确认。
- `src/api/workspace.ts`：组件的数据入口；IPC 与 HTTP 只负责传输。
- `src/api/setup.ts`：本机系统能力适配。系统目录选择、权限申请和 Electron webview 按实际能力启用。
- `src/features/setup`：工具、模型来源及桌面权限引导；不含演示状态。

页面使用已确认的 Quiet Tide 材质与等宽字体，只有 Cala 字标使用手写体。Session 记录、审批、统计与关联来源均来自 Core，草稿和界面偏好可保存在客户端。

## 界面语言

组件用 `appearance.t` 或 `uiText`，桌面主进程从 `src/i18n/catalog.cjs` 读取同一套词条。新增文案放入 `src/i18n/locales` 下的七份词典，包含提示、错误和无障碍标签。动态值用命名占位符，保留用户内容、模型名称与外部工具原文。

`npm --prefix desktop test` 校验词条、占位符和界面内的文案。修改后先构建前端，再执行 `cargo build -p cala-core`，让 Core 内嵌最新的共用页面。

## 验证

构建 Core 与前端后运行 `node scripts/smoke_workspace_ui.cjs`，使用隔离的真实 Core、Chromium 和 Electron 验证配对、Setup、真实写入、重载和两端共用数据。脚本不启动 Agent、不调用模型、不进行账号授权。Chromium/Electron 路径目前使用 macOS 安装位置。

[竞赛交互](../docs/design/proposals/topic-arena/race-compact.md)用 `node scripts/smoke_race_ui.cjs` 复测。先在仓库根目录运行 `npm --prefix desktop run build` 和 `cargo build -p cala-core`，并安装 `crates/cala-core/browser` 的依赖和 Chrome。测试使用隔离 Core 和仓库测试 Agent，覆盖桌面、手机、键盘、减少动态效果、跨端采用与隐藏项审批。运行 `python3 scripts/smoke_races.py` 检查工作区隔离、子任务竞赛、冲突和重开。
