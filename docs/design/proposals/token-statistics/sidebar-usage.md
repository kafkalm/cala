# 左下角用量 · 桌面与 Web

![220 px 桌面 Web](sidebar-web.png)　![展开侧栏](sidebar-mac.png)　![收起侧栏](rail-mac.png)

## 常态

展开侧栏后，底部最多显示三个账号，按 Core 返回的账号顺序排列，首次查询没有读数时显示「—」。额外账号显示为 +N。同时有 5 小时和每周额度时，上行显示 5h，下行显示 7d。若同一周期有多个模型组，取该周期最低余量，悬停可见对应组名。其他情况只显示剩余比例最低的一条，未知比例不画条。收起侧栏后保留可点击的迷你额度条。按设备和账号分别记录查询结果。前两次失败保留上次读数，连续三次失败显示「—」，成功后重新计数。同一条失败缓存只计一次。确认没有支持额度的账号时仅显示 Token 和设置。

- 点击额度区打开全部账号，查看各周期重置时间或刷新。点浮层底部的「管理订阅」直达当前执行设备的设置 → Agent → 模型来源。数据来自当前执行设备的 `/v1/providers/usage`，Core 缓存成功结果 5 分钟，失败结果 30 秒。API 消耗金额和订阅额度分开统计。
- 柱状图悬停或键盘聚焦显示当前项目范围内今日和近七天 Token 数。有用量时，按本地自然日绘制七列，今天在最右侧。近七天累计已记录的用量，无读数显示「—」。点击打开原统计页，返回后焦点回到图标。
- 齿轮打开设置。项目列表移除 Token 统计。iOS 从[顶栏用量](ios/README.md)进入。

[初稿](sidebar-usage.png) · [额度实测](quota-mac.png) · [多周期实测](quota-windows-web.png) · [悬停实测](brief-web.png)。截图来自隔离的 Core 和仓库 CLI 测试账号。

常驻账号行和额度浮层与 Setup、订阅管理共用 PlanBadge。展开时额度区上下各留 6 px，标题与账号列表之间留 8 px。单周期行高 28 px，双周期行高 38 px，账号之间留 4 px。5h 和 7d 两条进度条的中心相距 18 px。各列间隔 6 px，窄侧栏出现双周期时统一缩至 4 px。套餐胶囊共用一列，左右边缘对齐，文字居中。没有套餐时名称占两列，进度条仍与其他行对齐。悬停可见完整账号名、套餐和当前显示的额度周期。

额度浮层左右各留 16 px，周期、进度条和剩余比例在所有账号间共用列宽。日期与额度行间隔 5 px，不同周期间隔 12 px。列表过长时只滚动账号区。

[Gemini 测试账号](quota-gemini-mac.png)通过 Antigravity 上报 5 小时和每周两个周期。常驻行同时显示 18% 和 72%，点开可分别查看重置时间。

![双周期和单周期混排](sidebar-dual-mac.png)　![窄侧栏双周期](sidebar-dual-web.png)

## 参考

[Orca 状态栏](https://github.com/stablyai/orca/blob/main/docs/site/content/docs/agents/usage-tracking.mdx)按余量突出最紧张的限制，空间不足时折叠。[T3 侧栏](https://github.com/pingdotgg/t3code/blob/e8e9691f6f07e944663889c87514933527aae302/apps/web/src/components/sidebar/SidebarChrome.tsx#L206-L226)使用图标，另有[会话详情额度](https://github.com/pingdotgg/t3code/blob/e8e9691f6f07e944663889c87514933527aae302/apps/web/src/components/chat/ThreadDetailsUsage.tsx#L505-L568)和[多账号额度页](https://github.com/pingdotgg/t3code/blob/e8e9691f6f07e944663889c87514933527aae302/apps/web/src/components/usage/UsageLimitsPooled.tsx#L641-L698)。
