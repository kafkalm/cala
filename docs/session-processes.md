# 会话进程与性能基线

## 桌面资源监控

左下角波形按钮显示本机 Cala 总负载，覆盖所有空间。Core 汇总已登记的 Agent、侧边问答、会话终端和全局终端，再补齐 Core 本身及其余子进程。Electron 按 PID 合并桌面进程，内嵌网页渲染进程单列为浏览器。配对设备不计入。

默认按会话归并进程，点击会话名可跨空间打开。展开查看 PID 和监听端口，右键可结束允许操作的进程。点击 CPU 或内存排序，底部可切换为按类型分组。

图表保留最近一分钟的采样。CPU 按整机逻辑核心数折算，内存按各进程驻留集相加，共享页可能重复计入。彩条表示各组占 Cala 内存的比例。面板展开每 2 秒采样，收起每 15 秒采样，窗口隐藏时暂停。任一指标达到整机的 80% 时入口变橙。只允许结束持有有效操作标识的子进程。

## 进程归属

```text
执行机上的 cala-core（共享本机 MCP 服务）
├── 普通会话 A
│   ├── 独占 Agent A ── Shell、开发服务器
│   ├── 侧边聊天 ────── 独立问答进程
│   └── 内置终端 ────── PTY Shell 及其子进程
├── 普通会话 B
│   └── 独占 Agent B ── cala-mcp（仅限需要 stdio 的客户端）
└── Cala Bot
    ├── 主会话池 → 按调用方、空间和 Agent 配置恢复原生线程
    └── 后台池 → 委托、定时任务和并发请求各用独立线程
```

- Codex、Claude Code 和声明支持 HTTP 的 ACP 客户端直连同一个 [MCP 地址](agents.md#local-mcp-transport)。每个 Agent 进程使用独立临时凭据，进程释放时失效。
- 同一个 Topic 或工作目录里的会话可以并行运行。每个普通会话同一时刻执行一轮，进程只给该会话复用。没有全局固定并发上限。Bot 两个池各自按 Agent 类型最多保留一个空闲进程，120 秒后释放。该容量只限制闲置进程。
- [进程登记表](../crates/cala-core/src/processes.rs)跟随 Agent、侧边问答和 PTY 的生命周期。按父子关系向下查找，再补上原进程组中已被重新托管的成员。完全脱离原进程树和进程组的服务无法可靠归属。不通过端口或相同目录猜测归属。
- [查询接口](api.md)由实际执行机提供，支持本地、配对和 Mesh 路径。返回进程名、树中父节点、PID、系统 CPU 百分比、RSS 和可操作子进程的监听端口。读取不经过会话命令队列，不能唤醒或保活 Agent。
- 普通读取共享最多 500 ms 的系统快照。新进程登记前的快照不可复用。空闲回收只接受到期后才开始的采样，同时到期的检查在 10 ms 内合并。Core 本身没有常驻的进程扫描定时器。64 个同时发起的回收检查在单测中共享同一份新快照。
- CPU 使用执行机的 `ps %cpu`，不同系统的平均窗口不同，多核可超过 100%。总内存是当前进程树 RSS 之和，可能重复统计共享页。基准使用 MiB。

## 结束进程

- Agent、终端主 Shell、侧边问答、Cala MCP 和归属不明的进程只读。执行机重新采样，核对会话登记、进程启动身份和父子关系。结束整棵树还需成员完全匹配。macOS 使用 audit token，Linux 使用 pidfd。无法绑定实例时拒绝操作，不按数字 PID 或进程组发信号。
- 子树按从叶到根的顺序逐个发送信号。操作期间进程仍可能自行退出、启动新进程或处理信号。无法确认结果时刷新并重新选择，不追杀新成员或脱离原归属的进程。
- [真实 PTY 验收](../scripts/smoke_terminal.cjs)覆盖本地与配对执行、跨会话拒绝、过期选择、子树变化、普通结束、强制结束和监听端口。[内核身份测试](../crates/cala-core/src/processes/control.rs)覆盖相同 PID 的错误启动身份、失效根进程与父节点不一致。

## 回收顺序

普通会话默认静默 600 秒才尝试释放 Agent。执行中、待审批、待输入、额度受限或有已知后台工作的会话不进入回收。Core 跟踪 Claude 后台任务、ACP 工具状态以及 Codex 子线程。[后台事件判断](../crates/cala-core/src/runtime/idle.rs)与[会话循环](../crates/cala-core/src/runtime/session.rs)分别处理协议和计时。

[空闲期限](../crates/cala-core/src/runtime/idle.rs)以单调时钟计算。翻阅历史、监控、预测和心跳不会延长时间。设 `CALA_SESSION_IDLE_SECS=0` 时禁用自动退出和工作树触发的提前检查。

到期时重新采样 Agent 子树及独立进程组，复查当前线程、原生恢复能力、队列与未完成 RPC。[进程身份检查](../crates/cala-core/src/processes/release.rs)允许直接挂载且可核验的 Cala MCP 中继。macOS 上对限定版本的 Codex 辅助进程还核实父子关系、二进制、工具调用和网络套接字。未知子进程或检查失败按 30、60、120、240、300 秒退避。独立终端只占用目录。

确认可退出后关闭标准输入并等待实际退出。超过 3 秒显示 `exit_timeout`，保留进程登记及目录占用，拒绝新的执行请求。此前已入队的工作按序交接。队列空时释放会话入口。下次发送或原生压缩按原线程恢复，打开历史不预热。资源响应中的 `retirement` 可以区分空闲、工作中、等待重查和退出中。详见[双层回收与实测](design/proposals/session-reclamation/verification.md)。

任务、Cala Bot 和侧聊没有整轮时限。即使长时间没有输出，仍可等待完成或手动停止。旧配置 `CALA_RUN_TIMEOUT_SECS` 已移除。

手动压缩没有总时限。可在上下文窗口或空白输入框旁停止，取消后保留原会话。停止请求绑定当前压缩操作，过期请求不会打断后续对话。

Radar 按项目汇集不同来源的反馈。最早一条等待约 2 秒、积满 20 条或有反馈到期重试时，下一次扫描即可取批。每批最多 20 条，共用一个临时 Session 和一次提问。Core 根据模型窗口估算可用空间，计入指令、历史候选、反馈和回复余量，空间不足时提前拆批。模型未提供窗口时按 16,384 token 估算。单条仍过长时只截短发给模型的内容，保留原文。

同一项目通常按批顺序处理，后一批能看到前一批新建的问题。不同项目可以并行，全局最多 4 批。某批运行满 60 秒后，如有空位，同项目可以再运行一批，优先让尚未开始分析的项目使用空位。原批继续运行，分析没有总时限。暂停项目会取消在途分析，重新启动后继续处理未完成的反馈。

Core 按问题组保存结果，逐条保留反馈来源。同一新问题只要包含带 X 原帖链接的通知邮件，就整组等待人工审核。缺失、重复或无效的结果在两分钟后只重试受影响的反馈。若两个批次同时发现了新问题，允许对尚未匹配的组再复核一次。

验收使用真实 Codex 客户端和本地脚本化的模型响应，由 Codex 启动本机 Node HTTP 服务。缩短空闲期至 2 秒后，经过多轮检查仍能请求同一 PID 的服务。Electron 与浏览器显示同一个服务 PID。停掉服务并关闭终端后，保持面板打开也能观察到 Agent 释放、列表清空。续聊时恢复原生会话。此检查覆盖空闲回收，主动结束、切换 Agent 和退出 Core 另有生命周期。

## 2026-12-18 本机基线

另见 [12 月 21 日的看板、统计与会话性能复测](performance-review.md)。会话历史条数与同时运行的 Agent 进程数分开测试。

macOS，10 核，32 GiB，Release Core，Codex CLI 0.177.4。每批在同一个 Topic 创建独立会话，同时提交请求。所有客户端到达本地模型端点后统一放行。每个会话冷启动一次、热续聊五次、回收后恢复一次。三档共 651 轮全部完成，验证了续聊 PID 不变、恢复后 PID 改变、原生会话 ID 不变、并发请求标记隔离。

| 并发与原始结果 | 冷启动 P50 / P95 | 续聊 P50 / P95 | 恢复 P50 / P95 | 整批进程树查询 P95 | 进程树合计 RSS 采样中位数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [1 × 5 批](benchmarks/session-processes/release1.json) | 211 / 236 ms | 17 / 18 ms | 178 / 184 ms | 34 ms | 111 MiB |
| [8 × 5 批](benchmarks/session-processes/release8.json) | 423 / 514 ms | 58 / 77 ms | 377 / 461 ms | 34 ms | 887 MiB |
| [16 × 3 批](benchmarks/session-processes/release16.json) | 793 / 930 ms | 87 / 136 ms | 610 / 823 ms | 35 ms | 1,834 MiB |

8 并发时，续聊 P50 比冷启动低约 86%。16 并发时，续聊 P95 为 136 ms，整批进程树查询 P95 为 35 ms。

计时从测试客户端开始提交到本地模型 HTTP 端点收到请求头。包含本机 HTTP、Core 调度、Agent 客户端开销，排除真实模型推理和公网。进程树查询在模型请求到达后计时，包含缓存命中和重新采样。RSS 在同一时刻抽样，不含 Core、桌面和测试端点。P95 取上整排名，单并发的冷启动与恢复各只有五个样本。回收测试将静默期缩至 2 秒，以 150 ms 间隔检查释放。表中并发数是验证规模，编译、索引、长上下文和供应商限流都可能改变容量。

### 复跑与横向比较

```sh
cargo build --locked --release -p cala-core
python3 -B scripts/bench_sessions.py --sessions 1 --groups 5
python3 -B scripts/bench_sessions.py --sessions 8 --groups 5
python3 -B scripts/bench_sessions.py --sessions 16 --groups 3
cargo build --locked -p cala-core
python3 -B scripts/smoke_processes.py
python3 -B scripts/smoke_agents.py
node scripts/smoke_terminal.cjs
python3 -B scripts/smoke_mesh.py
```

基准需要本机 Codex 和 Python，压缩请求可能需要 zstd。使用独立 HOME、临时工作区和本地响应。64 路隔离测试使用轻量协议客户端，核对独立 PID 和会话 ID，定向中断一路，其余 63 路继续完成。

与其他项目比较时固定硬件、客户端版本、同一工作目录策略、提示长度、工具集和模型端点。分别报告启动、续聊、恢复、RSS、异常率与回收后的残留进程，记录不支持的能力。这里没有 Orca 或 T3 的同条件跑分。[Orca 的采样实现](https://github.com/stablyai/orca/blob/68e91f6631da958e8d2512f151691679dca2bd64/src/main/memory/collector.ts)和[PTY 树归属](https://github.com/stablyai/orca/blob/68e91f6631da958e8d2512f151691679dca2bd64/src/main/memory/pty-process-trees.ts)可用于对照架构。
