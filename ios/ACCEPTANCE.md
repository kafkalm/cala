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
