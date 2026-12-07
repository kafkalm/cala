# Token Statistics · 已确认设计

2026-12-07。用户确认按原版实现。[概念稿](concept-v1.png)数据仅为示例；验收见 ../../approved-implementation.md。

图像审阅：整体层级、配色及原位详情符合方向。生成图的日格行列数不精确，实际实现严格七行、52/53 周；顶部保留现有独立 Token 与速率控件，不照抄图中的合并仪表；项目选择与侧栏高亮需保持一致。

## 动线

顶部 Token 指标 → Token Statistics → 点击日期查看当天统计；返回恢复看板。继承当前 Space 与 Project。页面项目选择器可切换全部项目／单项目，年份选择器默认当前年。顶部指标被隐藏时，当前范围菜单提供同一入口。

## 页面

沿用 Quiet Tide 材质、系统等宽字体与既有字号。页面标题 22px；分区 17px；正文 13px；控件 12px；日期与图例 11px。无辅助副标题。

- 顶部：返回、标题、项目与年份。
- 概览：全年累计 Token、有记录的活跃天数、单日峰值。统计不完整时各项标识 Partial；未知不是零。
- 主体：七行全年日历，月份、星期、四档蓝紫用量和零值底色。未来日期不可选。年度内共用固定色阶；未知／部分数据用纹理和标识区别，避免与零混淆。
- 悬浮或键盘聚焦显示日期、准确 Token 数与完整性；点击固定下方详情，不另开弹窗。默认选中今天；历史年份默认最后一个有活动日期。
- 日详情仅展示日期、Token、turn 数、统计完整性。支持 Agent / Model 分组表；不新增费用、Input/Output 或连续打卡指标。
- 空状态保留全年网格和已知零值；加载用骨架；失败原位重试；离线设备有 Partial 状态，不伪装成零。
- 窄窗保持日期格尺寸，热力图局部横向滚动并定位选中日期；概览换行、详情纵排。浅深色同一组件。支持方向键移到相邻日、Enter 选中、Escape 关闭提示，提供语义化日数据替代视图。

## 接口现状与实现缺口

现有 `GET /v1/spaces/{id}/monitor?from_ms=&to_ms=&project_id=` 只返回一个区间汇总；配对设备有同等代理接口。字段 `total_tokens`、`complete`、`turns` 可用于日详情，不能直接支撑全年日历的高效加载。

实现需在现有 telemetry 查询链路补充批量按日聚合能力，每个 host 一次请求。日界限遵循用户本地时区，以显式 UTC 日界限覆盖 DST；turn 按开始日归属，后到 usage 回写原日期。沿用原始去重与累计增量计算，不叠加 provider 配额或上下文大小。跨设备每个 host 只计一次；离线、未知、部分报告的完整性贯穿日格与总量。年度指标由相同日桶计算，避免重复计数。具体接口与存储查询在批准后沿现有 Core 实现确定并更新 docs/api.md。

真实 Host 数据与浏览器 demo 分离；共享前端组件与两端构建。批准后验证聚合边界、跨年／闰年／DST、累计报告去重、部分数据，以及浅深色、窄窗、长项目名、键盘操作和双端主路径。

## 参考

- [GitHub contributions calendar](https://docs.github.com/en/account-and-profile/how-tos/contribution-settings/viewing-contributions-on-your-profile)：年日历、选择日期查看详情；不复制 GitHub UTC 归日规则，遵循 Cala 本地日接口口径。
- [Cala 已确认设计](../../approved-implementation.md) 与 [Quiet Tide](../../references/quiet-tide-approved.png)。
- modern-web-guidance：已检索 accessibility 与 interest-triggered-tooltips；本轮只出概念稿，尚未应用代码。

## 确认与实现

用户于 2026-12-07 选择原版，已完成共享 Base UI 页面、按日聚合接口与双端验收。多设备口径与验收记录见 ../../approved-implementation.md 和 ../../../api.md。

2026-12-07：按用户要求将多设备读取统一收敛至 Core，并复用既有 ChoicePicker 与表格增加 Agent / Model 分组。分组表展示年度与所选日期，日历保留总量。modern-web-guidance responsive-table 指南已应用：语义化 table、可聚焦滚动区域和 sticky 行列标题。
