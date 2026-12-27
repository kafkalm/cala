# Cala iOS

[iOS 页面](../desktop/src/ios/App.tsx)独立构建。Swift 管理应用生命周期、系统配色、相机取景、主机连接和钥匙串。WKWebView 从包内加载 HTML，桌面端与 iOS 共用业务逻辑和通用组件。

手机 Web 和 iOS 的入口、能力差异与桌面专属操作见[手机端功能表](../docs/mobile-features.md)。

## 构建与安装

需要 Xcode 27.2、已安装的 iOS Simulator runtime，以及 `desktop/node_modules`。在仓库根目录执行：

```sh
bash ios/Scripts/build-simulator.sh <simulator-udid>
```

也可打开 `ios/Cala.xcodeproj`，选择 Cala scheme 和模拟器后 Run。构建脚本运行 `node build.mjs ios`，在 `ios/Resources/` 生成 `index.html` 和供 JavaScriptCore 使用的 `pairing.js`。产物位于 `ios/build/Build/Products/Debug-iphonesimulator/Cala.app`。不要设置 `CODE_SIGNING_ALLOWED=NO`：模拟器钥匙串需要本地签名，无需 Apple 开发者账号。

`project.yml` 是工程配置源。修改后先在仓库根目录执行 `npm --prefix desktop run build:ios`，让 XcodeGen 能收集这两个资源，再执行 `cd ios && xcodegen generate`。生成的 Xcode 工程一同保存。日常构建直接打开已有工程即可。

## 配对

首次使用，在电脑的「设置 → 设备 → 配对码」生成 8 位码。在 iPhone [引导页](../docs/design/proposals/mobile-pairing/README.md) 点「连接电脑 → 扫码配对」，对准电脑上数字上方的图像。相机画面在本机处理，只有识别出的 8 位码会交给配对页面。也可以手动输入或粘贴 8 位码。若电脑无法生成短码，点「复制链接」，再点手机配对码下方的「粘贴链接」。App 通过 [Cala Pair](../docs/remote-pairing.md) 解析短码，核对主机身份后向主机兑换凭据并存入钥匙串。后续打开直接进入工作区。

邀请链接由 App 本地解析，无需访问 Pair。输入框也兼容原有的邀请 JSON 和手机链接。主机需有可达的局域网、HTTPS 或自建 Relay 入口。v2 邀请通过 MeshChannel 校验主机证书并建立连接。短码默认入口来自 [pair-urls.txt](../assets/shared/pair-urls.txt)，调试时可用 `CALA_PAIR_URL` 覆盖，设为空字符串关闭短码查询。

网络变化和返回前台时重新选择连接地址；失效凭据返回配对页。网络错误保留凭据，不自动重放可能已执行的写请求。外部链接由系统浏览器打开，原生桥接仅接受包内主页面消息。

真机签名须配置开发者团队。本轮不含推送通知或 App Store 分发。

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

短码测试使用本地 Cala Pair。先按 [Pair 验收](../docs/remote-pairing.md) 启动本地 `cala-pair` 或 Worker，再用 `CALA_PAIR_URL=http://127.0.0.1:8799 node ios/Scripts/run-ios-fixture.cjs` 启动测试主机。在上面的 xcodebuild 命令中加入以下参数，依次检验一次性兑换、输错重试、重启和已配对手机邀请新设备。

```sh
CALA_UI_FIXTURE_ORIGIN=http://127.0.0.1:5165 -parallel-testing-enabled NO \
  -only-testing:CalaTests/MobileHostTests/testShortCodeRegistrationAndReplay \
  -only-testing:CalaUITests/WorkspaceTests/testFirstConnectionWithCode \
  -only-testing:CalaUITests/WorkspaceTests/testInviteFromPhone
```
