# 04　看板同步

[六项总览](README.md)　/　[前次列表差量实验](../../alma-research.md)

**沿用现有同步方式，完整卡片快照从 16 KiB 起协商 gzip。** 你在手机看第 800 张卡，另一张卡来了审批。目标是及时显示可用的处理入口，当前卡、输入焦点和滚动位置保持稳定。全程 0 次操作。

## 为什么撤掉新差量协议

[客户端已经请求卡片摘要](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/workspace-routes.cjs#L172)，[快照与运行进度分开处理](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/spaces/useWorkspaceSnapshot.ts#L24-L53)。本轮对真实 Core 发起本机 HTTP 请求，协商 gzip，得到以下响应体大小。

| 已完成的卡片 | 首次打开 | 空闲且未变化 | 另加 1 张运行卡，刷新进度 | 这张卡完成，刷新结构 |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 2,491 B | 18 B | 666 B | 4,478 B |
| 20 | 34,188 B | 18 B | 668 B | 36,180 B |
| 1,000 | 58,478 B（gzip） | 18 B | 673 B | 59,522 B（gzip） |

按 [仓库基准脚本](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/scripts/bench_workspace.py)生成每卡一个已完成任务、一个回合的样本。等待初始扫描稳定，先持 `revision` 核对，再启动一条额外任务。拿到新快照后带 `progress_key` 查询，待它结束后再用同一键查询。上表后两列都比初始多一张卡，三组总数分别为 2、21、1,001。仅统计响应体，未计请求头、往返、渲染和耗电。生成的样本内容重复度较高。

- **空闲**　命中原游标只返回 `unchanged`。单机运行进度走[原有局部查询](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/queries/board.rs#L150-L217)，[最多覆盖 128 个计时中的话题](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/queries/board.rs#L308-L335)。表里只有一个活动项，不能推算 128 路也只有 673 B。
- **结构变化**　新增提问、归档、任务完成等继续取完整快照。任务、待处理请求与卡片一起更新，避免点进空审批。[已有刷新合并](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/spaces/workspacePolling.ts#L1-L26)会处理读到一半发生的写入。无需再保存一套底稿、行摘要、位置或差量游标。
- **多机**　[聚合查询](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/federation/board.rs#L40-L116)在无其他主机和中转时才能走上述单机进度分支。具备权限的直连聚合有自己的空闲版本判断。保留原有跨机授权、离线缓存和重新取数逻辑。

## 压缩门槛与实测

现有 [HTTP 压缩](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/compression.rs#L26-L52)只处理至少 128 KiB 的响应。20 张卡的完整快照没有达到门槛。另取三份同规模的完整响应体，用仓库现有 `flate2::Compression::fast()` 分别压缩，**34,188 B 降到 2,408–2,410 B**，解压逐字节一致。这是改动前的独立压缩实验。

本分支只降低完整卡片快照的门槛。用不同标题和任务正文对照两个构建，每组本机 HTTP 请求 6 次取中位数。20 张卡由 34,353 B 降为 2,819 B，耗时从 4.71 ms 增至 7.23 ms。0、1 张不压缩，1,000 张在两个构建均压缩。逐组核对解压后的卡片数、顺序、编号与标题。未测移动网络上的首帧耗时和耗电。

**验收**　覆盖 0、1、20、1,000 张卡和 128／129 个活动项。边读边归档、恢复、竞赛采用、两端同时回答、切配对和网络恢复。对照同一时刻的完整快照，不能漏卡、重复、错位或失去输入。若正读的卡被归档，落到仍可见的相邻卡。涉及多机时单列结果。
