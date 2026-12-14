# Cala iOS

原生 iOS 安装包，内含与 Electron/Web 共用的界面。Swift 管理 Scene 生命周期、主机连接和钥匙串；WKWebView 从包内加载 HTML，不打开 Safari，不依赖预览服务器。

## 构建与安装

需要 Xcode 27.2、已安装的 iOS Simulator runtime，以及 `desktop/node_modules`。在仓库根目录执行：

```sh
bash ios/Scripts/build-simulator.sh <simulator-udid>
```

也可打开 `ios/Cala.xcodeproj`，选择 Cala scheme 和模拟器后 Run。构建会重建共享桌面/Web 界面并复制到 App，产物位于 `ios/build/Build/Products/Debug-iphonesimulator/Cala.app`。不要设置 `CODE_SIGNING_ALLOWED=NO`：模拟器钥匙串需要本地签名，无需 Apple 开发者账号。

`project.yml` 是工程配置源；修改它后执行 `cd ios && xcodegen generate`。生成的 Xcode 工程一同保存；日常构建不要求安装 XcodeGen。

## 配对

从桌面端复制配对邀请 JSON 或手机链接，粘贴到 App 的「配对邀请」。App 直接访问现有 Core API，凭据只保存于钥匙串；不需要 Core 提供 `/mobile` 页面。桌面生成的邀请 JSON 和新版手机链接均保留 local_url、remote_url 和 host_id，连接前校验主机身份。旧手机链接只包含一个地址，因此不提供双线路切换。

网络变化和返回前台时重新选择连接地址；失效凭据返回配对页。网络错误保留凭据，不自动重放可能已执行的写请求。外部链接由系统浏览器打开，原生桥接仅接受包内主页面消息。

本轮不含相机扫码、推送通知或 App Store 分发；真机签名须配置开发者团队。

## 隔离验收

```sh
node ios/Scripts/run-ios-fixture.cjs
# 另一个终端：
xcodebuild -project ios/Cala.xcodeproj -scheme Cala \
  -destination 'platform=iOS Simulator,id=<simulator-udid>' \
  -derivedDataPath ios/build -testLanguage zh-Hans -testRegion CN CODE_SIGN_IDENTITY=- test
```

测试主机固定为 `127.0.0.1:5165`，使用临时数据目录和仓库 fixture Agent，不访问个人任务。测试覆盖原生配对、钥匙串恢复、任务派发、审批响应、跨主机请求拒绝和凭据撤销。测试需使用专用模拟器，因为会替换其 Cala 配对。

`CalaUITests` 在安装的 App 中操作，需要你、Session、审批、项目看板、新建任务、输入与重启均走真实 UI。单独运行可追加 `-only-testing:CalaUITests`。

折叠验收追加 `CALA_FOLD_CHECK=1`：日志出现 `CALA_WAIT_CLOSED` 后在 Device Hub 合拢，出现 `CALA_WAIT_OPEN` 后展开；各步骤等待 90 秒。该模式需要操作者配合，普通测试不等待折叠。

键盘模式在 Device Hub → Device → Keyboard 中切换。验收结果与当前限制见 [ACCEPTANCE.md](ACCEPTANCE.md)，连接层测试不能替代屏幕交互验收。

已配对邀请测试 `CalaUITests/WorkspaceTests/testInviteFromPhone` 使用本地 Cala Pair。先按 [Pair 验收](../docs/remote-pairing.md) 启动本地 Worker，再用 `CALA_PAIR_URL=http://127.0.0.1:8799 node ios/Scripts/run-ios-fixture.cjs` 启动测试主机，给 xcodebuild 传入 `CALA_UI_FIXTURE_ORIGIN=http://127.0.0.1:5165`。测试在设置里邀请、复制、取消并核对主机状态。
