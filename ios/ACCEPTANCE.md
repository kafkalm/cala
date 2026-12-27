# iOS App 验收记录 · 2026-12-03

环境：Xcode 27.2 (27B52)，iOS 27.2 (24B91014)，iPhone Duo 模拟器。设备数据位于 TiPro9000；不是物理 iPhone 实机验收。

## 已验证

- 独立 `now.cala.mobile` 安装包从桌面图标启动，包内 WKWebView 显示 Cala 配对页，不打开 Safari，不访问预览服务器。
- 已修复 iOS 27 Scene 生命周期要求、Xcode 资源未复制、未签名构建无法访问钥匙串（-34018），以及首次网络通知取消连接的问题。
- 签名构建成功；真实模拟器上的原生集成测试覆盖配对、钥匙串恢复、读取 Spaces、派发 fixture Task、审批后任务完成、拒绝跨主机请求、撤销凭据和恢复未配对状态。
- Device Hub 中实际切换 Duo 合拢、展开横屏、展开竖屏，配对页正常显示，没有应用崩溃。
- 共享前端 TypeScript 检查通过，桌面/Web 产物已重建，13 项 CJS 回归测试通过。

## 交互结果与剩余限制

- **原 Duo 模拟器初始化已通过。** 首次迁移期间使用与 Duo 相同屏幕类别的兼容尺寸，35 个插件全部成功。恢复原生 Duo 尺寸后再次冷启动，苹果记录仍为 `success=true`，原有 Cala App 启动成功。[首次启动诊断与复现](diagnostics/duo-initialization.md)
- 已获用户授权使用 XCTest UI 自动化。已实际通过：需要你 → Session → 审批完成、重启后恢复配对、项目列表 → 项目看板 → 新建任务 → 显示问题。
- 已通过展开/合拢再展开的 Session 与草稿保持，以及横竖屏切换草稿保持。使用 WebView 实际 bounds 判断尺寸，不能用包含键盘窗口的 Application frame。折叠通过结果：`build/Logs/Test/Test-Cala-2026.12.03_00-08-58-+0800.xcresult`。
- 修复原生 WKWebView 短键盘附件栏遮挡输入操作区；修复后测试通过：`build/Logs/Test/Test-Cala-2026.12.03_00-12-09-+0800.xcresult`。浏览器原有阈值不变。
- 完整 App UI 测试已通过（2026-12-03 10:33）：草稿输入与旋转、Done 收起键盘后审批、重启恢复、项目列表滚动、进入看板、新建 question 任务、输入 Blue、Done 后提交、显示 Answered question。结果：`build/Logs/Test/Test-Cala-2026.12.03_10-32-19-+0800.xcresult`。直接点击被裁切的审批按钮不作为有效测试操作；本次覆盖的是收起键盘后提交。Duo 内屏 XCTest 截图返回黑图，未作为视觉证据；Device Hub 截图可显示实际 App。
- Duo 模拟器竖屏项目列表返回位置已验证。独立 Host 创建 48 个测试项目，上滑三次后打开编号 24 的项目看板，点「返回项目」。该行顶部进入前和返回后均为 152 pt，仍可点击。回归用例为 `testLongProjectListRetainsPositionOnReturn`。物理设备验收尚未进行。
- 本次 Electron 窗口检查因 CUA 会话超时未完成，Web 交互也未重新完成；当前变化仅在原生桥接存在时启用。无扫码相机、推送、真机签名或商店分发验收。

## 可复现入口

- `Cala.xcodeproj` → Cala scheme → iPhone Duo → Run。
- `scripts/build-simulator.sh <UDID>` 构建并安装。
- `ios/Scripts/run-ios-fixture.cjs` 启动独立真实 Core 与 fixture Agent；不接触个人任务。
- Xcode 原生测试结果位于本地 `build/Logs/Test/*.xcresult`。

实现参考：[Apple WKWebView](https://developer.apple.com/documentation/webkit/wkwebview)、[原生消息回复接口](https://developer.apple.com/documentation/webkit/wkscriptmessagehandlerwithreply)。按 modern-web-guidance 查询了消息来源校验；来源与网络地址在 Swift 层校验，未为此增加浏览器 Origin API 依赖。

键盘适配参考 modern-web-guidance 的 form-factor-adaptation：保持文本与操作控件避开系统 UI；使用 visualViewport 的可用高度，同时处理原生短附件栏。

## 移动缓存

2026-12-03 使用独立 Duo 模拟器、单独的配对数据库和可断开的本机代理验收。

| 场景 | 结果 |
| --- | --- |
| 执行机断开，强杀 App 后从图标重开 | 原 Session、已读正文和草稿可读，旧审批不可提交。恢复连接后审批可用。另一客户端完成审批，手机收到完成回执并移除旧按钮，草稿仍在。 |
| 项目长列表 | 第 24 行打开项目后返回，测得进入前和返回后行顶均为 152 pt。断线强杀后，该行仍可见、可点击，坐标误差在 2 pt 内。 |
| 覆盖安装 | 上一版已访问测试项目，覆盖安装新签名构建，在首次启动前断开测试主机，仍能进入该项目并从本地恢复项目列表。 |
| 长会话中段 | Chrome 共享渲染器的 180 条消息样本中，重开后保持第 171 条，顶部相对偏移均为 7.25 CSS px。切到宽屏后仍为第 171 条，偏移 7.625 CSS px。 |
| 容量与分页 | Chromium IndexedDB 实写 100 个短会话及 260 个各约 1 MiB 的工具输出。触发回收后，100 个短会话和看板均保留。再追加数据后，P1 内容为 238,083,940 字节。重开并追上新增 600 条事件后，共 815 条，逐 ID 对账通过。 |
| 兼容与共享界面 | 旧 Core 形状的 1,200 条全局事件按 Task 筛出 600 条。真实 Core 测试覆盖交错 Task 的双向分页。Electron 三栏看板与 Session、Chrome 项目切换与建任务、横竖屏和 320 px 窄屏交互均通过。 |

Duo 的网络实验切断 App 到执行机的实际 HTTP 路径。物理手机的系统磁盘压力、从点击图标起算的真机首屏 P95 仍待测量。

**复测入口**

- 桌面目录下执行 `./node_modules/.bin/electron tests/mobile-cache.electron.cjs`。实验在独立临时配置中运行并自行清理。
- 运行 `CALA_CACHE_NETWORK_TEST=1 node ios/Scripts/run-ios-fixture.cjs`，独立 fixture Core 监听 `127.0.0.1:5168`，配对 local URL 指到 `http://127.0.0.1:5166`。启动 `node ios/Scripts/cache-network-proxy.cjs`。给 xcodebuild 传入 `CALA_UI_FIXTURE_ORIGIN=http://127.0.0.1:5166 CALA_CACHE_NETWORK_TEST=1`。
- 用例 `testOfflineSessionRelaunch` 验证 Session、草稿与审批。用例 `testLongProjectListRetainsPositionOnReturn` 验证项目列表。在后一用例完成的设备上保留 App 数据，覆盖安装并设置 `TEST_RUNNER_CALA_CACHE_UPGRADE_TEST=1`，运行 `testOfflineAfterUpgrade`。

## 2026-12-12 · 手机导航与项目切换

本轮使用 iPhone Duo（iOS 27.2）和 iPhone 16 Pro（iOS 18.3）模拟器，连接独立测试 Core。真机观感仍待确认。

- 按 [Apple 的 Duo 布局指引](https://developer.apple.com/design/human-interface-guidelines/designing-for-iphone-duo)在 Device Hub 展开、合拢并旋转。原生层读取系统给出的控件侧边和遮挡区。侧边可用时导航沿边排列，受遮挡时回到安全区。玻璃效果由共享页面绘制。
- `testMobileProjectNavigation` 检查导航触控范围、项目切换与返回，保留列表、看板及菜单截图。`testLongProjectListRetainsPositionOnReturn` 在 110 个项目中验证当前菜单项可直接点击，返回原列表后行顶偏移不超过 2 pt。
- `testFloatingGoToWithKeyboard` 使用屏幕键盘输入、清空、重新输入并打开新建表单，检查输入内容保留。WKWebView 可能整体上移页面，测量可见区域时需计入 `visualViewport.offsetTop`。

浏览器按 [WebKit 公布的视口](https://webkit.org/blog/18486/webkit-features-for-safari-27-1/#viewport-sizes)覆盖内外屏、横竖屏和分屏，另测 320 px 窄屏。检查列表和看板末项、按钮间距、当前选项与返回位置。

## 2026-12-13 · Duo 连续旋转

- 浏览器连接独立 Core，检查[外屏竖向](../docs/design/proposals/duo-expanded/board-portrait.png)、[外屏横向](../docs/design/proposals/duo-expanded/board-landscape.png)、[展开宽屏](../docs/design/proposals/duo-expanded/board-wide.png)。看板根据扣除导航和安全区后的宽度展示一、二或三列。连续切换 16 次后仍选中「已完成」。50 个测试项目中，竖屏首项变为横屏右列后再转回，首项顶部保持在列表内 8 px。
- 同一会话在两轮各 12 个视口中保持输入焦点、草稿和附件。工具区在宽屏与对话并排，窄屏单独显示。桌面与移动端的共享流程由 `scripts/workspace_journeys.cjs` 覆盖。
- Duo 模拟器通过竖屏项目导航、看板滑动及项目切换。锁屏期间 XCTest 的方向变化没有改变 WebView 尺寸，原生连续旋转仍待验证。运行 `testMobileProjectNavigation` 时设置 `CALA_ROTATION_CHECK=1`，在 Device Hub 按日志提示交替转至横屏和竖屏两轮。用例检查实际宽高、当前阶段及项目切换入口。

## 2026-12-13 · Duo 会话笔记本模式

- 在 iOS 27.2 Duo 模拟器打开独立 Core 的待处理会话。选择 Partially Open，旋转至横向折痕。[会话在上屏，审批在下屏](../docs/design/proposals/duo-tabletop/tabletop.png)。切换到 Open、再折起，原地更新布局。转至左右折叠时恢复宽屏会话。
- [问答](../docs/design/proposals/duo-tabletop/question.png)中输入文字，切换[软件键盘](../docs/design/proposals/duo-tabletop/keyboard.png)和外接键盘，开合后检查文字与焦点。测试后清空输入，未提交。
- 浏览器回归在 669 × 951 的同一窗口中连续切换两次折叠和展开，验证折痕留空、末项审批可触达、动作顺序、草稿、焦点和附件。原生姿态识别单独在模拟器验证。

## 2026-12-14 · Duo 看板与会话

- iOS 27.2 的独立 Duo 模拟器，签名 WKWebView 加载同一份前端，连接隔离的真实 Core。3 项原生集成测试和 4 条 UI 主流程通过，覆盖配对、中文键盘搜索、切换项目、长列表返回、创建、审批和回答问题。[实际尺寸截图和操作记录](../docs/design/proposals/workspace-polish/README.md)
- 单独验证邀请码撤销、断网重启会话与升级后离线阅读。96 个以上项目时，返回列表保持原位置，断网重启后偏差在 2 pt 内。
- WebView 重载后保留 8 个待补选文件。补选一个同名文件后仍有 7 个待选，逆序补齐后恢复原顺序，发送重新可用。通过文件输入框注入测试文件，未验证实体 iPhone 或系统相册。

## 2026-12-16 · 手机首次连接

[iPhone 16e 实录](../docs/design/proposals/mobile-pairing/iphone.mp4) · [Duo 实录](../docs/design/proposals/mobile-pairing/duo.mp4) · [设计与操作路径](../docs/design/proposals/mobile-pairing/README.md) · [复测命令](README.md#配对)

- iPhone 16e（iOS 18.3，浅色）和 iPhone Duo（iOS 27.2，深色）均使用签名 App、隔离 Core 和本机 Cala Pair。检查了主屏幕图标、分页、数字键盘、单格改码、关掉面板再打开、系统长按粘贴、错误后直接输入新码、连接、重启和邀请新设备。重启直接显示工作区。
- 在本地给配对请求增加约 1.8 秒延迟。填满第 8 位后，键盘和输入面板收起，电脑屏幕上的小岛亮起 Cala 标志色，光点移向手机。主机确认后才出现「已连接」。配对失败会回到输入界面并重新弹出键盘。Web 和 Electron 回归覆盖弱网等待、配对码失效、撤销与重新连接。另在移动浏览器检查了七种语言、减少动态效果、手动翻页、滑动关闭和焦点返回。
- 原生集成测试覆盖短码重复兑换、钥匙串恢复、旧链接、带直连地址的 v2 邀请与凭据撤销。此次验收使用模拟器和本地服务，未在实体 iPhone 上复测新版，也未验证公网服务或跨网连接。

## 2026-12-18 · 独立 iOS 构建与 Cala Bot

iPhone 16 模拟器，iOS 18.3。Xcode 直接打包 iOS 页面。验证使用隔离的 Core、本机配对服务和测试 Agent。[查看实际截图](../docs/design/proposals/cala-bot/04-ios/README.md)。

- 首次用短码配对、重启、钥匙串恢复、撤销授权和旧邀请粘贴通过。iOS App 保留与原版本相同的存储标识。
- 在浅色与深色下检查 Cala Bot 的底部输入、键盘避让、草稿、概览、动态、交付物、定时任务和设置。逐级返回、关闭和下拉收起均回到同一对话。20 个执行中任务和 3 条待处理事项共用同一概览。
- Go To、看板、长项目列表返回、会话旋转、审批、创建 Topic、离线重启与重连通过。验证离线升级时，先单独运行 `testLongProjectListRetainsPositionOnReturn` 并保留其最后打开的项目看板，紧接着覆盖安装并运行 `testOfflineAfterUpgrade`。中间运行会话测试会改变重启时恢复的页面。

本次未在实体 iPhone 上验收。

## 2026-12-27 · 扫码配对

在 iPhone 16 Pro 和 iPhone 16e 模拟器（iOS 18.3）使用独立 Core 和本地 Cala Pair 验收。[浅色入口](../docs/design/proposals/mobile-pairing/scan-entry.png) · [深色入口](../docs/design/proposals/mobile-pairing/scan-entry-dark.png)

- `testOpticalPairing` 使用桌面渲染的固定帧，验证四种方向、前导零和空白帧拒读。
- 单独联调时，用 Core 签发的有效短码渲染一帧，将 iOS 识别结果交给 MobileHost。兑换、读取工作区、拒绝重复兑换和撤销授权均通过。
- `testFirstConnectionWithCode` 覆盖[相机不可用时继续输码](../docs/design/proposals/mobile-pairing/scan-fallback.png)、错误重试、首次连接和重启恢复。
- 模拟器没有后置相机。实体 iPhone 的授权提示、取景方向、对焦与跨屏识别仍需实测。
