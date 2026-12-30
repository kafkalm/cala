# Cala 桌面内存与原生 GPU 渲染评估

2026-12-27 · 仓库 `68b9ac73` · 动手复刻前的研究记录

> 后续已实现独立 GPUI 桌面端。[交付说明](desktop-gpui/README.md)、[性能对比](desktop-gpui/performance.md)和 [UI 还原度](desktop-gpui/ui.md)记录了后续实测。下文数据保留原始环境和实验假设。

**推荐先保留 Electron，分开治理 Agent 驻留和图形内存。** 若优化后的桌面仍超预算，做独立 GPUI 会话窗口对照。只为省内存，暂不在 Chromium 上再叠一套原生渲染器。

## 本机实测

macOS arm64，已有开发实例，Electron 45.5.0，Debug Core。启动目录所在 checkout 为 `b17f421d`，早于本工作树的全窗模糊移除。未重启、未切换用户页面，未验证其加载的打包文件版本。运行会话包含研究工作本身。以下既非空载基线，也不能用来判断泄漏。

按主进程的父子关系取样，使用 `ps` 的 RSS 和 `footprint --noCategories -f bytes` 的物理足迹。00:22:02、08、14 三次均为 31 个进程。整树 Summary Footprint 约 1,958、2,034、2,037 MiB。下表取中间一次，分组为进程值之和，与系统汇总有小幅差异。

| 进程 | 数量 | 足迹 MiB | RSS MiB |
|---|---:|---:|---:|
| Codex 主进程 | 6 | 1,174 | 2,617 |
| Codex 下游进程 | 19 | 153 | 429 |
| Electron GPU | 1 | 402 | 127 |
| Electron 页面 | 1 | 173 | 367 |
| Electron 主进程和 Utility | 2 | 109 | 338 |
| Core | 1 | 27 | 68 |

- [资源采样](../desktop/resource-usage.cjs)按 PID 合并 Core 的 RSS 和 Electron 的 [workingSetSize](https://www.electronjs.org/docs/latest/api/structures/memory-info)，[面板](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/monitor/resourceModel.ts)按组求和，共享页可能重复。独立采样的 RSS 合计约 3.85 GiB，非面板读数。[Apple 对物理足迹的说明](https://developer.apple.com/videos/play/wwdc2022/10106/)解释了可丢弃干净页及图形资源计量。不要把 RSS、足迹、JS 堆和纹理相加。
- 另一次 GPU 分类采样约 429 MiB，其中未映射的图形占用 212、IOSurface 139、IOAccelerator 图形项 32 MiB。不能把这三项全归给某个 CSS 效果。按 1440 × 868、2 倍、每像素 4 字节估算，单张全尺寸缓冲就约 19 MiB，原生也要付这笔成本。
- 复查时 6 个 Codex 均有非中继直接子进程，共见 12 个 `node_repl`。[普通会话](../crates/cala-core/src/runtime/session.rs#L557)默认[静默 600 秒](../crates/cala-core/src/config.rs#L89)后才尝试回收。[子树检查](../crates/cala-core/src/processes.rs#L358)只豁免直属 Cala MCP 中继。这些树在当时不能通过该条件。未确认哪些已空闲，不能推断它们都能释放。先区分常驻工具、含状态的 REPL 和真实后台工作，核实恢复语义再调整策略。
- 单独运行[高亮函数](../desktop/src/shared/session/codeHighlight.ts)处理仓库 `transcript.ts`，Node 25.6.1、highlight.js 11.12.0，每组预热 10 次再测 50 次，共 3 组。29,406 字节输入生成 117,425 字节 HTML、2,399 个 span，单次 P95 为 7.8–8.3 ms。只计字符串生成，不能据此推算 Electron 帧率或 DOM 常驻内存。

## 已有对照与仓库证据

此前 Cala 会话「分析 Cala 内存占用偏高的原因与优化方案」原始记录（任务 `0abf9f27-c165-4867-9f07-ad0036bbf2a5`，事件 31463、31584）使用物理足迹。空工作区 1440 × 868 @2x，每组 5 次采样中位数，[移除全窗模糊](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/palette.css#L160)前后 GPU 浅色 182.7 → 54.8 MiB，深色 369.3 → 137.4 MiB。不能套用到长会话。[看板历史测试](performance-review.md)的 16.6 ms 是 Chrome 看板帧间隔中位数。

| 现有链路 | 优先验证的假设 |
|---|---|
| [BrowserWindow](../desktop/main.cjs#L32) 未主动禁用加速。[Chromium](https://developer.chrome.com/docs/chromium/renderingng-architecture) 可在合成线程滚动并由 GPU 绘制。[终端](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/session/SessionTerminal.tsx#L164)显式启用 WebGL，失败回退 DOM | 看到 GPU 进程仅证明它存在。等 gpu-info-update 后用 [getGPUFeatureStatus](https://www.electronjs.org/docs/latest/api/app#appgetgpufeaturestatus) 查合成、栅格化和 WebGL，结合 [contentTracing](https://www.electronjs.org/docs/latest/api/content-tracing) 分离脚本、布局、绘制与合成 |
| [历史合并](../desktop/src/api/offline.ts#L328)累积页，事件变化会重算 [transcript](../desktop/src/shared/session/SessionFrame.tsx#L1081)。[消息列表](../desktop/src/shared/session/SessionContent.tsx#L497)初始 40 组，向前再加 40，跳转可扩得更大 | 仅当前会话就可能同时保留原始事件、消息和远离视口的 DOM。分开限制事件页和可见组，保留未完成轮次、选区和[阅读锚点](../desktop/src/ui/readingPosition.ts)。完整轮次复用结果，只更新流式尾段 |
| [代码块](../desktop/src/shared/session/RichCodeBlock.tsx#L71)生成高亮 HTML，展开补丁按行挂载，[源码预览](../desktop/src/shared/session/SourcePreview.tsx)使用 CodeMirror，[工具标签](../desktop/src/shared/session/SessionTools.tsx#L378)保持挂载 | 对比大代码块、预览和终端各自增量。只为可见块高亮，限制缓存。隐藏终端先测释放图形资源能省多少，保留 PTY、滚动历史和未保存编辑 |

## 架构与迁移判断

```mermaid
flowchart TB
  E[现有 Electron · DOM 输入和会话] --> I[preload IPC 与主进程]
  L[可选局部原生 · Metal 或 wgpu] -.共享纹理.-> E
  I --> C[现有 Rust Core · HTTP 与事件游标]
  G[独立 GPUI 窗口 · 原生输入和可变高列表] -->|直接访问相同 API| C
  C --> D[SQLite · 历史和任务状态]
  C --> A[Agent 与工具进程]
  C --> T[终端 PTY]
```

两种客户端择一运行。[Core API](api.md)复用鉴权、任务、消息事件、回复和审批。使用 `/v1/events?task_id=…&tail=true` 读取最近 100 个事件，用 before/after 翻页、跟进，处理 reset 和 rebased。终端另走升级连接。原生端要重接 [IPC 路由](../desktop/feishu-menu.cjs#L63)、宿主启动、配对、远端转发，移植 [TS 事件折叠](../desktop/src/shared/session/transcript.ts)并用同一批真实事件比对。简版历史接口缺少完整工具事件。

| 路线 | 成本与取舍（工程判断） |
|---|---|
| Electron 收敛资源 | 低至中。复用现有输入、搜索、选择、复制、编辑与预览。重点是给活跃页面的 DOM、数据和纹理设上限 |
| 局部原生 | 中至高。只针对追踪确认的独立重绘区域。原生绘制后通过实验性 [sharedTexture](https://www.electronjs.org/docs/latest/api/shared-texture) 交给 Chromium，需要管理[各平台句柄](https://www.electronjs.org/docs/latest/api/structures/shared-texture-handle)、释放时机、缩放和命中测试。保留两套缓存可能更贵 |
| GPUI 完整客户端 | 高。可去除常驻 Chromium 壳，复用[可变高列表](https://docs.rs/gpui/latest/gpui/struct.ListState.html)及[输入协议](https://docs.rs/gpui/latest/gpui/trait.InputHandler.html)。仍需实现文本整形后的选区映射、中文预编辑、候选定位、跨块复制、无障碍和快捷键。CodeMirror、xterm、Mermaid、内嵌网页与交互图需替换或按需加载 WebView，计入总成本 |
| 直接从图形 API 搭客户端 | 最高。[wgpu](https://docs.rs/wgpu/latest/wgpu/) 可覆盖 Metal、Vulkan、D3D12 等，不提供编辑器和输入法。[Metal](https://developer.apple.com/documentation/quartzcore/cametallayer) 可精细控制 Mac 缓冲，无法直接覆盖 Linux |

仓库[启动说明](../README.zh-CN.md#L111)以 macOS 和 Linux 为主。GPUI 在 [Mac](https://gpui.rs/docs/platforms/macos/) 用 Metal，[Linux](https://gpui.rs/docs/platforms/linux/) 需验证 Wayland、X11 和 Vulkan 或 OpenGL。[Windows](https://gpui.rs/docs/platforms/windows/) 有 D3D11 与 DirectWrite，Core 进程控制、PTY 和安装包仍需单独验收。

## 最小实验与决策门槛（建议值，尚未运行）

1. 同机、同屏幕倍率、相同明暗主题、同一 Release Core。分别跑当前 Electron、仅优化事件和 DOM 窗口的 Electron。若仍超预算，再跑独立 GPUI 窗口，仅实现读取、滚动、代码、选择和中文草稿。用同一批真实会话，保持 Agent 负载一致。窗口功能不同只比较空载与同功能增量，不把精简原型收益当作全量收益。
2. 空工作区、100 和至少 10,000 个真实事件各跑 5 轮。向上翻页、反向滚动、搜索跳转、流式追加、展开大补丁、贴底、切换关闭 20 次，单独加测终端和网页。每秒采样进程足迹，分别报窗口稳态中位数、峰值、关闭 60 秒后残留。Agent 另做 0、1、6 路空闲与后台任务对照，记录未回收原因。
3. 优化后长会话桌面进程组稳态较当前版本下降 ≥25%，关闭后较预热基线多 ≤50 MiB。60 Hz 滚动帧间隔 P95 ≤20 ms，超过 33 ms 的帧 <1%，补页锚点漂移 ≤2 px。100 次拼音选词、撤销、换行、混排测试零误发、漏字和候选错位，跨块复制与原文一致。后台任务零误杀，符合条件的会话到期后 30 秒内释放、续聊保持原生会话 ID。
4. 只有 GPUI 在等功能场景比优化后的 Electron 桌面组再省 ≥30% 且 ≥150 MiB、峰值不升、输入与滚动全部达标，才投入下一阶段的完整工具链验证。否则保留 Electron。
