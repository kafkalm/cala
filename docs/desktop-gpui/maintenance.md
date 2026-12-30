# Cala 桌面端独立评审与维护建议

> **历史评审，问题发生在重构前。** 五条缺陷已修复并增加定向回归。后续优先开发 GPUI。[增量验证与新包](transition.html) · [模块地图与维护指南](../../crates/cala-desktop/README.md)
>
> 下文保留当时的复现步骤、计时和维护成本估计。源码行号对应当时的工作树，当前入口以开发指南为准。

基线为 `68b9ac73`，评审对象为本工作树的 GPUI 源码和桌面测试。一个未继承对话的子 Agent 以 `max` 独立静态审查。随后在 Apple 芯片 Mac 上用隔离副本、GPUI 调试构建、真实 Core 和受控的测试 Agent 逐项复核。只跑相关增量，未修改产品代码。以下记录修复前的行为。

## 使用中会遇到什么

### P1 · 断线重试会清掉新话题草稿

**复现**　选远端 Git 分支，在本机 Core 等待获取分支时断开客户端响应，再点创建。两次提交使用同一个操作编号。第二次得到 HTTP 202 和 `pending`，GPUI 随即关闭表单，磁盘草稿数变为 0。第一次请求最终返回 400，没有新话题。允许 Git 成功的对照组只创建了一个话题。Electron 同样没有查询最终回执，但失败复核时表单、原文和错误提示仍在。

**补测**　让第一次请求明确失败，再恢复 Git 服务。GPUI 原文重试仍收到 400，Git 累计只执行了一次。改一个字后提交，Git 第二次执行并成功。原因是[未改内容会复用操作编号](../../crates/cala-desktop/src/forms/creation.rs#L493)，[Core 也会记录失败结果](../../crates/cala-core/src/api/receipts.rs#L223)。

**原因与修法**　[本机请求](../../crates/cala-desktop/src/api/remote.rs#L121)把全部 2xx 当成完成。[创建回调](../../crates/cala-desktop/src/forms/creation.rs#L556)在 ID 为空时也进入[删除草稿](../../crates/cala-desktop/src/forms.rs#L610)。复用远端已有的[回执判断](../../crates/cala-desktop/src/api/remote.rs#L49)，匹配操作编号和状态。结果未知时保留输入、附件和原编号，查询[最终回执](../../crates/cala-core/src/api/receipts.rs#L78)。确认未创建且失败后，允许用户用新编号原文重试。拿到有效结果才关闭表单。

**验收**　在[现有重试用例](../../scripts/desktop/creation-test.cjs#L78)上增加首次请求仍在进行和失败后环境恢复两种情况。失败应保留输入，无需改字即可重试。最终成功只创建一次，重新进入能找到正确对象。

### P1 · 附件上传时改模式，普通任务创建后没启动

**复现**　在已有 Topic 添加会话，让本机 Core 暂缓返回上传结果。普通提交时保持模式，创建后调用一次 `/run` 并完成。上传中打开竞赛，仍请求 `/tasks`，随后没有调用 `/run`，任务停在 `queued`。反向切换时，竞赛创建成功后又发了一次 `/run`，返回 409。

**原因与修法**　[提交时](../../crates/cala-desktop/src/forms/creation.rs#L489)已确定请求，上传后却[重新读取界面模式](../../crates/cala-desktop/src/forms/creation.rs#L541)。提交期间像 [Electron](../../desktop/src/shared/topics/RaceFields.tsx#L30) 一样禁用相关选择，回调只用提交时的模式和目标。保留各模式的独立草稿。

**验收**　上传中鼠标和键盘都不能改变本次提交语义。普通会话只启动一次，已启动的竞赛不再额外调用 `/run`。上传失败能原地修改重试。

### P2 · 退出应用与关窗保存了不同的内容

**复现**　新建话题输入“原稿”，等保存后追加“追加”。立即按 ⌘Q 或直接请求应用退出，重开只剩“原稿”。关窗或等 560 毫秒再退出能保留“原稿追加”。普通待答问题输入后等 940 毫秒，⌘Q 重启答案仍为空，关窗重开能恢复。此前测过的会话主输入框走另一条路径。

**原因与修法**　[退出分支](../../crates/cala-desktop/src/application.rs#L331)早于表单和会话关闭逻辑，[应用退出回调](../../crates/cala-desktop/src/lib.rs#L378)仅保存主会话草稿。[新建表单](../../crates/cala-desktop/src/forms/creation.rs#L198)延迟 300 毫秒保存，[普通答案](../../crates/cala-desktop/src/requests.rs#L509)依赖关闭时采集。关窗、⌘Q 和系统退出共用最后一次保存，沿用[敏感字段排除](../../crates/cala-desktop/src/requests.rs#L284)。明确取消仍应清空。

**验收**　重启逐字读回用户输入，逐项验证取消、密码题、普通问题和未提交话题。分别扩展 [lifecycle](../../scripts/desktop/preferences-test.cjs#L77) 和 [requests](../../scripts/desktop/requests-test.cjs#L8)。

### P2 · 打开远端历史会话会暂停待发消息

**复现**　两台隔离 Core 在本机直连。打开已完成且有原生会话编号的 Codex 会话，`session/restore` 返回 404。预置一条等待消息并延迟状态查询，使预加载先返回，消息随后变为 `Paused`，界面显示 `Unsupported peer route`。无等待消息时也收到同一 404。

**原因与修法**　[Core 的跨设备路由](../../crates/cala-core/src/api/peers.rs#L292)未开放此操作。[GPUI](../../crates/cala-desktop/src/delivery.rs#L137)将失败写进消息队列，[队头暂停](../../crates/cala-desktop/src/delivery.rs#L421)会阻挡同一会话后续消息。参照 [Electron 的可选预加载](../../desktop/src/shared/session/SessionMessaging.tsx#L35)，对明确不支持该能力的响应跳过预加载，保留真正的失联或发送失败。

**验收**　两台 Core 验证有无待发消息两种情况，等待消息按序发送一次，普通 404 和掉线仍按原语义反馈。

### P2 · 两端长侧聊都会超过请求上限

**复现**　[Electron](../../desktop/src/shared/session/SideChat.tsx#L69) 和 [GPUI](../../crates/cala-desktop/src/side.rs#L141) 都发送全部侧聊历史。按相同结构直接请求真实 Core，每轮回答含 2,000 个汉字。带 21 轮历史追问“继续”，126,358 字节，返回 200。带 22 轮，132,374 字节，返回 413。有无操作编号结果相同。实际临界点由 UTF-8 和 JSON 编码后大小决定。

**修法与验收**　保留本地可读历史。按照 [128 KiB 请求限制](../../crates/cala-core/src/api/mod.rs#L392)为本次问题留空间，从最近的完整问答开始装入。两端共用边界样例，覆盖中文、转义符、单条超长输入和重试。核验组装后的真实字节数。

## UI 改动要花多少时间

### 改一次浅色主色的构建时间

| 常用命令 | 5 次的中位数 | 最快至最慢 |
| --- | ---: | ---: |
| Electron 桌面资源构建 | 1.67 秒 | 1.61–1.76 秒 |
| GPUI 当时的开发配置 | 9.18 秒 | 8.36–9.58 秒 |
| GPUI 开启增量编译 | 3.32 秒 | 3.28–3.49 秒 |

**实测**　分别在 [palette.css](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/palette.css#L3) 和 [ui.rs](../../crates/cala-desktop/src/ui.rs#L285) 更改同一颜色。先预热，每次换不同值并校验产物哈希。Electron 使用 [build:desktop](../../desktop/package.json#L8)，GPUI 使用带仓库补丁的调试构建，限制 6 个构建任务。两者交替执行，开启增量编译的一组单独预热后测量。未计 App 启动、运行期刷新、手测、类型检查或打包。

当时的开发配置关闭了 Rust 增量编译。本机只给开发命令设置 `CARGO_PROFILE_DEV_INCREMENTAL=true`，等待时间减少约 **64%**。结束时独立构建目录的 incremental 缓存约 598 MiB。该数字是磁盘占用。先给高频改 UI 的开发者选用，发布配置保持原样。

### 同样的需求，哪边更费工

下表为独立审查者的工程估计。假定开发者熟悉各自技术栈、Core 已提供相同接口，工作量包括实现和定向回归。Electron 每行按 1 倍计。没有对同一需求做两次完整开发计时，区间只用于排期讨论。

| 需求 | Electron 改动面 | GPUI 改动面 | GPUI 估计 |
| --- | --- | --- | ---: |
| 调已有主题色 | CSS 变量 | 共享颜色表 | 约 1 倍 |
| 项目表单接入一个已有字段 | [ProjectSetup](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/projects/ProjectSetup.tsx#L26) 集中处理状态、提交和布局 | [字段注册](../../crates/cala-desktop/src/forms.rs#L386)、[校验与请求](../../crates/cala-desktop/src/forms/navigation.rs#L61)、[布局](../../crates/cala-desktop/src/forms/navigation.rs#L254) | 1–1.5 倍 |
| 改竞赛切换、固定栏与键盘焦点 | [useComparison](../../desktop/src/shared/topics/RaceCompare.tsx#L31) 和 [Base UI Tabs](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/session/DesktopRace.tsx#L24) | 自己维护[可见栏与焦点](../../crates/cala-desktop/src/race.rs#L190)、[会话切换](../../crates/cala-desktop/src/race.rs#L346)和[键盘导航](../../crates/cala-desktop/src/race.rs#L737) | 1.5–2.5 倍 |

颜色和普通字段已经有复用基础。复杂交互的额外工作主要在焦点、滚动、异步状态和跨平台行为。构建耗时倍率不能用来推算人力倍率。

## 评审时的维护建议

1. **先保住输入和发送结果。** 先给上述路径增加定向回归，再调整创建回执、提交期间的模式、退出保存和远端预加载。现有 197 个场景仍有价值，本次发现的操作顺序要另外覆盖。
2. **合并侧聊保存。** [侧聊](../../crates/cala-desktop/src/side.rs#L85)每次输入都同步[序列化整份偏好并替换文件](../../crates/cala-desktop/src/lib.rs#L141)。放入 21 轮侧聊历史，连续输入 10 个字，每字后等 45 毫秒取样，结束后再等 550 毫秒。主输入观测到 1 版新草稿，128,694 字节。侧聊 10 版，合计 1,287,325 字节。这里统计文件内容，未测物理磁盘写入和掉帧。复用[主输入的 350 毫秒合并策略](../../crates/cala-desktop/src/session.rs#L510)，切换和退出时补存。目标是同一用例只出现 1 版完整草稿，立即退出不丢字。
3. **整理现有表单复用。** [账号](../../crates/cala-desktop/src/settings/accounts.rs#L438)、[API](../../crates/cala-desktop/src/forms/provider.rs#L297) 和 [Slack](../../crates/cala-desktop/src/settings/connections.rs#L394) 已共用[输入与焦点](../../crates/cala-desktop/src/forms/provider.rs#L10)、[弹窗布局](../../crates/cala-desktop/src/forms/provider.rs#L355)和[提交按钮](../../crates/cala-desktop/src/forms.rs#L727)。下次改表单时把这些共用逻辑集中起来，统一忙碌、回车、错误和焦点处理，保留各页面的业务校验。128 个 Rust 源文件中，96 个扩展了[同一个 Cala 对象](../../crates/cala-desktop/src/lib.rs#L208)。优先收拢曾发生串扰的状态，避免全面重构。
4. **让日常 GPUI 回归独立运行。** [根工作区](../../Cargo.toml#L1)未包含独立 GPUI crate，[现有 CI](../../.github/workflows/ci.yml#L19)不会检查它。为涉及 GPUI 的改动增加使用 [gpui-cargo.sh](../../scripts/desktop/gpui-cargo.sh#L42) 的构建和定向测试。保留 [固定基线检查](../../scripts/desktop/baseline.cjs#L8)用于正式对照，给[日常功能检查](../../scripts/desktop/check.cjs#L61)单独入口，避免改译文或图标也要重建 Electron 基线。
5. **优先改经常移动的测试控件。** 41 个 `*-test.cjs` 文件中静态数到 854 处数字坐标点击和 2,275 处固定等待。先把创建表单和设置页改成按控件名称定位、等待真实状态。拖动、命中区域与动画采样继续用精确坐标和时点。这些数量是源码出现次数。

## 评审时的切换条件

- **内存收益**　[较早的前台实测](performance.md)中，同机 120 轮会话含 Core 的中位数从 763 降到 192 MiB。本次没有重测内存。正式切换前再用目标构建复核前台内存、交互与中文输入。
- **建议决策线**　先消除丢输入、漏启动和错误暂停。下一轮用改色、表单和复杂交互各一项真实需求，记录开发、编译等待、回归与返工时间。若前台内存仍节省至少 40%，且三项合计工时增幅不超过 25%，可以扩大 GPUI 使用范围。25% 是建议的维护预算，团队可按需求频率调整。
- **范围**　本轮没有跑全量测试或复测 Linux。受控延迟、断线和长文本用于验证特定触发条件，不能推算线上发生率。历史画面达标率不能代替这些操作验证。
