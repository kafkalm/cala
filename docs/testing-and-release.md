# 测试与正式版 / Beta 兼容

## 当前状态

当前是开发运行方式，尚未实现独立的 Stable/Beta 安装包、更新通道或能力协商。

- Core 默认目录 `~/.cala`、端口 `4318`；可用 `CALA_DATA_DIR`、`CALA_LISTEN` 覆盖。
- GPUI 用 `CALA_URL` 选择 Core；Core token 从 `CALA_DATA_DIR/token` 读取，也可由 `CALA_TOKEN` 指定。只改数据目录而不改 URL，会连接到已运行的正式 Core。
- GPUI 的草稿与界面偏好保存在 `CALA_DATA_DIR/desktop.json`，`desktop.lock` 限制同一目录只有一个写入进程。侧聊历史由会话所在的 Core 存入 SQLite。
- iOS 目前只有 `now.cala.mobile` 一个 Bundle ID；没有独立 Beta Target。
- SQLite 的 `user_version` 为 24。侧聊使用新增的独立表，随任务永久删除。
- Peer protocol 为 2；它不是逐功能的能力表。新界面访问旧 Core 的新接口可能收到 404，目前不能承诺新旧任意混用。

## 现在怎么测

[性能回归与复测步骤](performance-review.md) 包含万级会话、归档、审批、并行会话和统计查询。

1. **桌面与 iOS**　按改动选择 [GPUI 用例](../scripts/desktop/README.md#日常开发)与 [iOS 测试](../ios/README.md)。使用 `bash scripts/desktop/dev.sh ui 组名/用例名` 自动隔离数据、用户目录和端口。
2. **验证业务**：先构建 Core，再运行仓库 smoke 脚本。这些脚本使用临时数据、临时端口和 fixture Agent，不接管日常数据。见下方命令。
3. **人工验收**：独立测试项目和测试群，走创建 Topic → 执行/审批 → 重启恢复；再测统计分组、来源跳转、跨设备读取、断线恢复和 Worktree 回收。飞书/Slack 的真实外链必须在已登录客户端里确认最终落点。
4. **手机**：按 `ios/README.md` 使用专用模拟器和测试 Host；界面共享不代表原生配对、外链或键盘已自动通过。

```sh
npm --prefix desktop run typecheck
npm --prefix desktop run build
npm --prefix desktop test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --locked
python3 scripts/smoke.py
python3 scripts/smoke_clone.py
python3 scripts/smoke_git_optional.py
python3 scripts/smoke_accounts.py
python3 scripts/smoke_agents.py
python3 scripts/smoke_peers.py
python3 scripts/smoke_ports.py
python3 scripts/smoke_radar.py
bash scripts/desktop/dev.sh ui side
npm test --prefix connectors/feishu
npm test --prefix connectors/slack
```

装好 `crates/cala-core/browser` 的依赖和 Chrome 后，运行 `node scripts/smoke_side_ui.cjs` 验证两个 iOS 客户端之间的侧聊历史，运行 `node scripts/smoke_workspace_ui.cjs --journeys` 验证工作区和会话操作。这些测试在隔离的浏览器中加载 iOS 包内页面，原生配对另用 [iPhone 模拟器](../ios/README.md#隔离验收)验证。

使用 `python3 scripts/smoke_preview.py` 检查 Core 的任务浏览器和文件预览。Playwright Chromium 的安装步骤见 [CI](../.github/workflows/ci.yml)。

## 建议落地的双通道（以下尚未实现）

| 隔离项 | Stable | Beta |
| --- | --- | --- |
| App 名称 | Cala | Cala Beta |
| Core 数据 | `~/.cala` | `~/.cala-beta` |
| 本机端口 | 4318 | 4319 |
| GPUI 草稿与偏好 | `~/.cala/desktop.json` | `~/.cala-beta/desktop.json` |
| iOS Bundle ID / 配对凭据 | `now.cala.mobile` | `now.cala.mobile.beta` |
| 项目与群聊 | 日常项目 / 正式群 | 测试仓库 / 测试群 |
| 更新源 | stable | beta，用户主动加入 |

两套 Core 各有自己的 Host 身份、token、连接器、附件和 Worktree。不要复制正式库后直接联网运行 Beta：副本还包含原来的配对、执行队列与项目绝对路径。升级演练需要禁止执行与连接器启动，或使用专门的 fixture 数据。

iOS 两个安装身份还应隔离钥匙串命名空间；Beta 重新配对，不自动沿用正式凭据。

## 新旧兼容规则与测试矩阵

建议先支持当前版 N 与上一个正式版 N−1，不承诺无限向后兼容。

| Client | Core | 发布门槛 |
| --- | --- | --- |
| N | N | 全功能通过 |
| N−1 | N | 旧功能正常；新增 JSON 字段不破坏旧客户端 |
| N | N−1 | 基础流程正常；不支持的新功能明确不可用，不误显示零用量/空来源 |
| Host N | Host N−1 | 混合设备仍可读取旧能力；不支持项显示缺失，不能破坏其他设备结果 |

先升级 Core，再升级桌面/手机。后续应让 Core 明确返回 schema/API 版本与功能能力，客户端按能力显示功能。保持现有接口字段语义，优先添加字段/端点；破坏性变化另开 API 版本。

本次特别检查：旧客户端传 `worktree:false` 时新 Core 仍默认隔离，这是已授权的行为变更；应在发布说明中明确。统计与来源新增接口不意味着旧 Host 已自动支持。

## 升级和回退

- 先完全退出旧 GPUI，备份整个数据目录。不要用两版同时写同一目录。若偏好有无法解码的字段，GPUI 先把原始内容另存到 `desktop-recovery-*.json`，再恢复能读取的字段。
- 先升级并重启任务所在的 Core，再更新 GPUI 与 iOS。已有的 GPUI `desktop.json` 和 `desktop-side/`、iOS 当前配对下的本地侧聊会在首次打开对应侧聊时分批导入。读取确认后才删除旧副本。导入中断后重开可再试。旧 Core 缺少历史接口，旧客户端也无法读取 Core 新增的记录。回退时同时保留升级前备份和新的 Core 数据库。
- 被移除的浏览器工作区和旧 Electron 的独立存储不由 GPUI 或 iOS 访问。换客户端前请另存仍需保留的内容。
- 在旧版本生成包含 Topic、会话、附件、来源和配对的 fixture；停止服务并备份，启动新版验证迁移与行为，重启后再次核对。
- 使用真实数据演练时，先停止所有会写入该目录的 Core/连接器，备份完整数据目录；项目工作区另行备份。在线 SQLite 备份应使用 [Backup API](https://sqlite.org/backup.html)，不能只复制正在使用的 `.sqlite` 主文件。
- 验证启动失败时迁移不留半成品；新版连续启动不会重复迁移。
- 回退方式是「旧程序 + 升级前备份」，不是让旧程序打开新 schema。恢复备份会丢失备份之后的变更，Beta 里的新任务不会自动合回正式版。
- Beta 验收通过后，从同一代码提交构建正式发布；重新验证 Stable 通道配置、版本信息和安装升级。`0.2.0-beta.1 → 0.2.0-beta.2 → 0.2.0` 仅为建议命名，尚未建立发布流水线。

## Git 可选依赖

- 执行机没有可用 Git 时，Core、Project 与 Inspiration 创建正常；新任务直接使用项目目录，不创建 Worktree。
- 设置 → 设备 → 开发工具显示所选执行机的 Git 状态，提供对应系统的官方安装指南和重新检测。Cala 不下载、不安装 Git。若安装改变了 PATH，需要重启执行机上的 Cala/Core 后重新检测。
- 安装 Git 后，新任务会为尚未初始化的 Project 建立 Git 仓库及首次提交，再创建 Worktree。首次提交遵循 `.gitignore`。已有仓库不自动提交后续修改。
- 已以原目录启动的会话持久化为无 Worktree，安装 Git、续聊及重启后都保持原目录。已有 Worktree 会话若失去 Git，则提示安装 Git，不悄悄切回项目目录。
- `smoke_git_optional.py` 在隔离 PATH 中启动真实 Core，覆盖无 Git 启动、Space/Project 创建、执行、文件预览、重启、运行中安装 Git、新任务隔离与旧会话目录保持。
