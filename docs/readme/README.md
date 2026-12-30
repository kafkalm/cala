# README 截图

在 macOS 上从仓库根目录运行。中英文 README 共用一套排版，各自引用对应语言的图片。首图跟随访客主题，展开下方的对比项可查看另一种外观。

| 需要更新的内容 | 命令 | 会复用的素材 |
| --- | --- | --- |
| 只改首图排版，或已手动换好原图 | `swift scripts/readme/render.swift` | 全部原图 |
| 只重拍 iPhone | `node scripts/readme/capture.cjs ios` | 桌面原图和全部功能图 |
| 只重拍旧版桌面（在 `electron-before-gpui` 检出中执行） | `node scripts/readme/capture.cjs desktop` | iPhone 原图 |
| 验证四张首图是否与原图一致 | `swift scripts/readme/render.swift --check` | 只读检查 |

## 合成首图

[排版脚本](../../scripts/readme/render.swift) 使用 Swift 和 AppKit 绘制背景、阴影、窗框和手机外框。只合成时无需运行 Cala。输入为无外框的 PNG，文件名由语言和主题组成，如 `zh-CN-light.png`、`en-dark.png`。

- [桌面](sources/desktop/) 使用 1320 × 738 的 Electron 内容区，按 2 倍分辨率导出为 2640 × 1476。
- [iPhone](sources/ios/) 使用 iPhone 16 Pro 模拟器的 1206 × 2622 截图，含状态栏。

脚本只重写内容有变化的 `board-*.png`。手动替换一张原图时，保留其文件名即可。更新后将原图与对应的合成图一起提交。

## 自动重拍

需要 Node.js、Python 3、Git 和本地构建的 Core。首次使用或切换代码版本后，按下列步骤准备依赖和构建产物。当前分支使用下列命令准备 iPhone 拍摄。旧版桌面截图仅用于复现历史版本，需在独立检出的 `electron-before-gpui` 中按当时的说明构建。

```sh
npm --prefix desktop ci
npm --prefix crates/cala-core/browser ci
npm --prefix desktop run build:ios
cargo build --locked -p cala-core
```

[拍摄脚本](../../scripts/readme/capture.cjs) 使用临时 Git 项目、独立 Core 和仓库的 [Codex 测试场景](../../scripts/fixtures/readme_board.py)。桌面拍摄还会更新协作、竞赛、雷达、待合入和 Cala Bot 五组功能图。各端拍完中英文和两种主题后自动合成首图。

iOS 拍摄需要 Xcode 和 iOS 18.3 模拟器运行时。可用 `CALA_README_RUNTIME` 指定 `xcrun simctl list runtimes` 中兼容 iPhone 16 Pro 的运行时标识。脚本为每种语言新建专用模拟器，完成后删除，不连接真机。

重拍会重置示例任务的计时。提交前检查两种语言的文字和 Git 状态是否完整，以及桌面、手机是否显示同一组任务。
