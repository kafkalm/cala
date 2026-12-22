# Token Statistics · 已确认设计

2026-12-21 确认[桌面统计与新建项目](dashboard/desktop.png)和 [iOS 统计](dashboard/ios.png)。汇总展示累计 Token、轮次、缓存命中率和预估费用。选择日期后可在下方查看当天用量和设备贡献。图表借鉴用户提供的 Context Insights 截图，保留 Cala 的项目和时间筛选。

桌面新建项目默认使用本地目录。切换到「从 URL 克隆」后，粘贴 Git 仓库地址，自动采用仓库名，可改名。默认由 Cala 管理，也可指定父目录。克隆成功自动选中项目，失败保留输入和重试入口。

2026-12-16 确认[页面主体](statistics.png)和[项目与日期筛选](filters.png)。筛选区采用第二张稿，默认时间为今年。

## 动线

桌面侧栏和手机项目列表提供常驻入口。原有看板指标和更多菜单继续可用。从看板进入沿用当前项目，从手机项目列表进入显示全部项目。筛选仅在统计页生效，返回保留原看板。

- 项目可按名称或设备搜索。同名项目显示设备名。选中后立即加载，切换范围时清空旧读数。
- 日期提供今天、近 7 天、近 30 天、本月、今年、去年和自定义范围。桌面双月并排，移动端单月。按应用后更新，取消或 Escape 放弃更改。
- 取消日历与明细切换。42 天以内按日绘制趋势，日历按周排列并标记日期。较长范围按月绘制趋势，日历用热力图。趋势、分布和日历统一按 Token 量展示。日历悬停显示日期和用量。方向键移动，回车选中。默认定位范围最后一天。
- 分布图可切换 Agent 与模型，按所选范围用量降序排列。设备贡献跟随选中日期。

## 数据

桌面与 Web 共用 [Core 的 token-activity 接口](../../../api.md)。执行机首次启用日汇总时固定记账时区，每轮按开始日期入账。客户端按本地日历选取相同日期，包含首尾两天，最长 366 天，可以跨年。汇总、活跃天数、峰值与热力图使用同一批日数据。缓存命中率以同时有缓存读数和输入计数的轮次汇总计算，费用按有价格依据的轮次累计美元金额，结算后的费用随日汇总保存，后续调价只影响新用量。无读数显示「—」，刷新失败时可在原位置重试。

## 参考

- [GitHub contributions calendar](https://docs.github.com/en/account-and-profile/how-tos/contribution-settings/viewing-contributions-on-your-profile)：年日历、选择日期查看详情；不复制 GitHub UTC 归日规则，遵循 Cala 本地日接口口径。
- [Cala 已确认设计](../../approved-implementation.md) 与 [Quiet Tide](../../references/quiet-tide-approved.png)。
- modern-web-guidance：已检索 accessibility 与 interest-triggered-tooltips；本轮只出概念稿，尚未应用代码。

## 确认与实现

用户于 2026-12-07 选择原版，已完成共享 Base UI 页面、按日聚合接口与双端验收。多设备口径与验收记录见 ../../approved-implementation.md 和 ../../../api.md。

2026-12-07：按用户要求将多设备读取统一收敛至 Core，并复用既有 ChoicePicker 与表格增加 Agent / Model 分组。分组表展示年度与所选日期，日历保留总量。modern-web-guidance responsive-table 指南已应用：语义化 table、可聚焦滚动区域和 sticky 行列标题。
