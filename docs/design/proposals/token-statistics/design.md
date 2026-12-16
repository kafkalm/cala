# Token Statistics · 已确认设计

2026-12-16 确认[页面主体](statistics.png)和[项目与日期筛选](filters.png)。筛选区采用第二张稿，默认时间为今年。

## 动线

桌面侧栏和手机项目列表提供常驻入口。原有看板指标和更多菜单继续可用。从看板进入沿用当前项目，从手机项目列表进入显示全部项目。筛选仅在统计页生效，返回保留原看板。

- 项目可按名称或设备搜索。同名项目显示设备名。选中后立即加载，切换范围时清空旧读数。
- 日期提供今天、近 7 天、近 30 天、本月、今年、去年和自定义范围。桌面双月并排，移动端单月。按应用后更新，取消或 Escape 放弃更改。
- 日历与明细共用所选日期。42 天以内按周排列并标记日期，较长范围用热力图。方向键移动，回车选中。默认定位范围最后一天。
- 概览显示各设备贡献。Agent 与模型按所选范围用量降序排列，同时列出选中日的用量。

## 数据

桌面与 Web 共用 [Core 的 token-activity 接口](../../../api.md)。在设备本地时区按日历日生成起止边界，包含首尾两天，最长 366 天，可以跨年。汇总、活跃天数、峰值与热力图使用同一批日数据。未知与部分数据保留标记，刷新失败时可在原位置重试。

## 参考

- [GitHub contributions calendar](https://docs.github.com/en/account-and-profile/how-tos/contribution-settings/viewing-contributions-on-your-profile)：年日历、选择日期查看详情；不复制 GitHub UTC 归日规则，遵循 Cala 本地日接口口径。
- [Cala 已确认设计](../../approved-implementation.md) 与 [Quiet Tide](../../references/quiet-tide-approved.png)。
- modern-web-guidance：已检索 accessibility 与 interest-triggered-tooltips；本轮只出概念稿，尚未应用代码。

## 确认与实现

用户于 2026-12-07 选择原版，已完成共享 Base UI 页面、按日聚合接口与双端验收。多设备口径与验收记录见 ../../approved-implementation.md 和 ../../../api.md。

2026-12-07：按用户要求将多设备读取统一收敛至 Core，并复用既有 ChoicePicker 与表格增加 Agent / Model 分组。分组表展示年度与所选日期，日历保留总量。modern-web-guidance responsive-table 指南已应用：语义化 table、可聚焦滚动区域和 sticky 行列标题。
