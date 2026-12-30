# Cala iOS 原生开发选型

采用 **Swift 6 语言模式，SwiftUI 主写界面，UIKit 负责长会话滚动和设备适配**。沿用 [iOS 18 最低版本](../../../../ios/project.yml)。普通 iPhone 和 Duo 共用一套页面、卡片和会话状态。

## 用一张话题卡划分职责

| 用户操作 | 技术选择 | 需要守住的体验 |
| --- | --- | --- |
| 切项目、查看看板 | SwiftUI，按可用宽度排成单列或三列 | 同一张话题卡只写一次。顶栏只显示项目，切换抽屉首行显示 Space |
| 左右滑卡片、点 `···` | 每列用 SwiftUI List 的行操作，菜单和长按共用动作 | 从左边缘返回时不触发卡片操作。滑动不能批准请求 |
| 进入长会话、回看历史 | UIKit 的 UICollectionView 管滚动和分页，SwiftUI 画消息和审批卡 | 以消息 ID 和屏内偏移恢复位置。读历史时新输出不抢滚动，读到末尾才跟随 |
| 打字、收键盘、开合 Duo | 沿用 UIKit 窗口与设备适配，SwiftUI 按可用空间排版 | 同一会话、草稿和阅读位置连续。外屏右栏展开后优先留右，半折时让出输入区 |
| 配对、搜索、新建、设置 | SwiftUI 页面，复用原生扫码和连接能力 | 保留现有配对和多机身份 |

绝大多数界面由状态决定，没必要用 UIKit 逐项管理卡片的显示和隐藏。长会话需要同时协调历史前插、流式增高、键盘和折叠，值得单独控制滚动。用 [UIHostingConfiguration](https://developer.apple.com/documentation/swiftui/uihostingconfiguration) 在 UIKit 列表里复用 SwiftUI 内容。若看板实测出现滑动冲突，也只替换列表容器。

**哑光外观**由 Cala 自绘实色底栏、侧栏和项目切换面板。SwiftUI 和 UIKit 的[标准控件都可能自动采用玻璃效果](https://developer.apple.com/documentation/technologyoverviews/adopting-liquid-glass)。系统键盘、权限弹窗由系统绘制。Duo 自定义栏使用 [Apple 的栏布局区域](https://developer.apple.com/documentation/technologyoverviews/adjusting-bar-behavior-on-iphone-duo)避开遮挡，展开后由应用保持同侧，不能仅靠系统自动排布。

## 迁移边界

- **保留** [MobileHost](../../../../ios/Cala/MobileHost.swift)、钥匙串、MeshChannel、Rust cala-mesh 和 [Core HTTP 接口与事件游标](../../../api.md)。桌面继续用 GPUI。两端共享数据协议和卡片语义。
- **重写** [WKWebView 宿主中的页面桥接](../../../../ios/Cala/App.swift)和 [React 工作区](../../../../desktop/src/ios/App.tsx)的界面与客户端状态。历史由执行机 Core 保存。升级时先迁移本机草稿、待发送内容、阅读位置和离线缓存，结果未确认的消息不能自动重发。
- **单独保留** [扫码解码器](../../../../ios/Cala/PairingScanner.swift)使用的 JavaScriptCore 与 `pairing.js`。移除网页 UI 时仍需打包这份资源。

## 第一轮怎么判断选型合适

用真实 Core 走完「切项目 → 滑卡 → 进会话 → 回看历史时收到新消息 → 输入草稿 → 展开再合拢 → 审批 → 返回原卡」。分别检查单任务、20 路竞赛、长会话和离线重启，复用[已有验收场景](../../../../ios/ACCEPTANCE.md)。重点看误触、阅读跳位和草稿丢失。

**本次仅做静态检查。** 工程目前使用 Swift 5 语言模式。[Swift 6 模式可按目标启用](https://www.swift.org/migration/documentation/migrationguide/)。本机 Xcode 26.3、iOS SDK 26.2 下，CalaMesh、MeshChannel、MobileHost 和 PairingScanner 在两种模式均通过类型检查，Swift 6 下扫码有并发警告。包含 App.swift 时 Swift 6 检查未通过，涉及旧 WebKit 回调签名和本机 SDK 缺少 Duo 接口。完整验证需使用[项目指定的 Xcode 27.2](../../../../ios/README.md)及对应运行环境。
