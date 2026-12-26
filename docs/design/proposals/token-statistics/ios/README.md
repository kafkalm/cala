# iOS 用量与 Cala Bot

| 项目列表 | 单项目看板 | 展开账号 |
| --- | --- | --- |
| ![底栏搜索旁的 Cala Bot](projects.png) | ![底栏新建旁的 Cala Bot](board.png) | ![额度周期与重置时间](reset.png) |

手机底栏将「需要你、看板、项目、搜索」放进同一个胶囊，Cala Bot 独立在右侧。打开[搜索](search.png)时暂时隐藏底栏，关闭后焦点回到搜索。进入单项目后，第四格原位换成「创建」。Duo 外屏和内屏使用同样顺序的竖向胶囊，Cala Bot 独立在上方。设置位于顶栏用量图标右侧。

[Duo 外屏](duo-outer.png) · [内屏竖向](duo-portrait.png) · [内屏横向](duo-inner.png) · [单项目看板](duo-board.png)

顶栏柱状图打开用量。所选执行设备有任一账号的可用额度降至 20% 或以下时，图标上显示橙点。iPhone 和 Duo 外屏从底部展开，Duo 宽屏从图标下方展开。

- **剩余额度**默认使用项目所在的执行设备。可以切换已配对的电脑，手动刷新。按 Core 返回的账号顺序排列，5 小时和每周额度并列为上下两条。设备离线时保留已知账号。每个账号前两次查询失败保留上次读数，连续三次失败显示「—」。点账号展开邮箱、各模型组和重置时间。
- **Token 统计**沿用当前项目范围，切换额度设备不会改变统计范围。显示今天和近 7 天的用量，点整块进入完整统计，返回后保留原看板。

![Duo 展开后的用量浮层](duo-expanded.png)

## 验收

用隔离的 Cala Core 和本地测试账号验证。截图中的额度和任务来自测试环境。

- Xcode 模拟器验证从项目进入设置并返回、打开用量、刷新、进入统计、返回和唤起 Bot。[iPhone](iphone.png) · [iPhone 用量](iphone-usage.png) · [Duo 外屏](duo.png) · [Duo 外屏用量](duo-usage.png)
- WebKit 加载 iOS 构建产物，检查项目列表、看板、Duo 展开、[深色外屏](duo-dark.png)和小屏横竖切换。两台配对 Core 验证切换设备时的账号与橙点。

## B2 确认稿

[iPhone](concept-iphone.png) · [Duo 外屏](concept-duo-outer.png) · [Duo 内屏](concept-duo-inner.png)

确认后将 Cala Bot 移到操作栏。七日图补充星期标记，方便辨认没有用量的日期。
