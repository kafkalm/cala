# Duo 初始化故障定位 · 2026-12-03

原 Cala Duo 已完成初始化。Xcode 27.2、iOS 27.2 (24B91014) 上，空白设备和原验收设备都通过了一次性兼容启动。两台设备随后以原生 Duo 参数重新冷启动，系统迁移记录仍为成功。

## 已验证的原因

ProgressUI 的 `PUIEnvironment.mainScreenClass` 查询 MobileGestalt 的 `main-screen-class` 并传入默认值 -1。同一查询改传 111 和 222，在原生 Duo 尺寸下分别返回 111 和 222。设备型号、宽、高、缩放和像素密度均能读取。

Apple 的 Duo 设备配置在 `capabilities.ScreenDimensionsCapability.main-screen-class` 声明 36。对探针进程的只读调用跟踪显示，运行时分类器读取模拟器的屏幕缩放、宽、高和像素密度。保持其他条件一致，依次输入外屏 1398 × 2034、内屏面板 1878 × 2670 和模拟内屏缓冲区 2007 × 2853，均无类别。输入 1206 × 2622 返回 36，1179 × 2556 返回 30。由此定位到 24B91014 的模拟器尺寸分类逻辑。底层 Apple 运行时本身仍有这个限制。

## 展开首次迁移

在专用空白 Duo 确认没有迁移记录后，于首次开机暂挂其迁移进程，使用 Device Hub 选择 Open，再恢复同一个进程。SpringBoard 后续收到的 OpenFlat 传感器样本比接收时刻早 29.33 秒，换算为 14:21:40，早于 14:22:03 的进度窗口创建。窗口仍按 1398 × 2034 查询，返回 -1；14:22:09 记录窗口事故，迁移结果为 false。另一轮系统已记录内屏为主屏、铰链 180°，此时独立重建同一窗口也仍读取外屏尺寸。

## 一次性兼容启动

以下命令针对关机且尚未初始化的测试 Duo。只在首次迁移启动中提供可解析为类别 36 的逻辑尺寸，实际外屏缓冲区一直是 1398 × 2034。

```sh
SIMCTL_CHILD_SIMULATOR_MAINSCREEN_WIDTH=1206 \
SIMCTL_CHILD_SIMULATOR_MAINSCREEN_HEIGHT=2622 \
  xcrun simctl boot "$UDID"
xcrun simctl bootstatus "$UDID" -b
```

等待系统写完 `data/Library/Preferences/com.apple.migration.plist`，确认 `DMLastMigrationResults.success` 为 true。然后恢复普通冷启动：

```sh
xcrun simctl shutdown "$UDID"
xcrun simctl boot "$UDID"
xcrun simctl bootstatus "$UDID" -b
```

原验收设备先完整关机克隆。新旧迁移文件比对一致后，将原设备上的旧失败记录移至该设备目录的 `cala-before-repair-migration.plist`，由系统重新执行迁移。35 个插件全部成功，系统自行写入 `success=true`。常规冷启动用时 2 秒，设备报告 1398 × 2034，结果保持 true，原有 `now.cala.mobile` 可启动。外盘关机备份名为 `Cala Duo backup before migration repair`。

## 对照实验

| 设备与运行时 | 数据位置 | 结果 |
| --- | --- | --- |
| 原 Cala Duo / 27.2 (24B91014) | TiPro9000 | Data Migration Failed |
| 前轮全新 Duo / 同版本 | TiPro9000 | 同样失败 |
| 本轮全新 Duo / 同版本、未安装 Cala | 系统盘 /private/tmp 独立 device set | 20 秒后同样失败，migration success=false |
| 本轮全新 iPhone 16 Pro / 18.3.1 (22D8075) | 同一个系统盘临时 device set | 19 秒 Finished，migration success=true |

主机 macOS 27.2.1 (26B131)，Xcode 27.2 (27B52)。测试时系统盘可用 33 GiB。独立 device set 无需更改原 CoreSimulator 软链接。

## 故障链与排除项

Duo 的 backboardd 与 com.apple.datamigrator 都记录 `Unsupported screen class -1`。后者显示迁移进度窗口后，最终记录 `Reporting migration failure due to migration progress window incident`。之前外盘实验 35 个迁移插件全部成功；本轮系统盘同样复现进度窗口故障。

由系统盘 / 外盘和有无 Cala 的对照，可排除 Cala 代码、个人配对数据以及单纯外盘路径造成故障。iOS 18 正常初始化说明不是所有 CoreSimulator 设备都无法启动，但不足以排除主机与新运行时之间的兼容问题。

`simctl runtime verify` 对 Duo 镜像返回 `Signature verified, signature is valid.`，没有镜像损坏证据。Duo 专用运行时不能创建 iPhone 17，simctl 返回 Incompatible device；不能把它当通用 iOS 27.2 运行时使用。

`xcodebuild -downloadComponent devicesupport -exportPath ...` 返回 `No matching device support package for tools version 27B52`。该命令没有找到可直接安装的匹配组件；这不等于已证明 Apple 所有渠道均无新版。

## 早期诊断边界

没有修改系统运行时、设备型号、迁移成功标记或关闭迁移服务来掩盖故障。未清空原设备，未重新下载相同镜像。后续的展开对照和兼容启动结果见文首。

Apple 的 [Xcode 27.2 发布说明](https://developer.apple.com/documentation/xcode-release-notes/xcode-27_2-release-notes) 没有列出本条迁移故障；其中确实另列 Duo 黑色截图与辅助功能无法读取屏幕内容的问题（187146039、187148389），不能混为同一根因。

## 复现

在新建临时目录中执行，避免操作现有设备：

```sh
mkdir -p /private/tmp/cala-duo-repro
xcrun simctl --set /private/tmp/cala-duo-repro create "Duo repro" com.apple.CoreSimulator.SimDeviceType.iPhone-Duo com.apple.CoreSimulator.SimRuntime.iOS-27-2-iPhone19-4
# 以下 UDID 使用上一条输出
xcrun simctl --set /private/tmp/cala-duo-repro boot <UDID>
xcrun simctl --set /private/tmp/cala-duo-repro bootstatus <UDID> -b
```

注意：本轮 `bootstatus` 即使输出 Data Migration Failed，进程退出码也为 0；必须检查输出和 migration plist，不能只看退出码。

原始关键日志见 [duo-migration-2026-12-03.log](duo-migration-2026-12-03.log)。本轮创建的两台系统盘临时设备在保留证据后清理，原设备保持不变。

## 运行时更换与真实迁移复测

在诊断设备上备份并移走旧迁移记录后，24B91014 重新执行插件，17 秒后再次返回 Data Migration Failed。独立诊断进程以系统迁移使用的参数创建 PUIProgressWindow，直接读到 errorDescription 为 unsupported screen class。观察到这一错误的还有新构建 24B91016s，后者全新设备首次启动 37 秒后失败，系统记录 success=false。窗口可以创建，迁移服务会把窗口返回的错误记为一次 incident。

另一台全新 Duo 使用 27.1 (24A94425)，首次启动 22 秒后失败，系统记录 success=false。用 simctl upgrade 将这台诊断设备升级至 27.2，重新启动 19 秒后仍失败。Xcode 27B52 的正式组件更新检查返回 No new updates for 27B52。

为满足镜像注册的空间要求，通过 simctl 回收了约 3.5 GiB 的 iOS 18.3 可重建 dyld 缓存。这两台版本对照设备和相应临时运行时已安排清理。原 Cala 验收设备保留。

另外查到并修复了 Apple 镜像注册错误。simdiskimaged 拒绝从外盘的 CoreSimulator/Caches/Personalization 读取个性化清单。现在 ~/Library/Developer/CoreSimulator 和 Caches/Personalization 都是系统盘上的真实目录，Devices 和 Temp 指向 TiPro9000 的原位置。原顶层链接备份为 ~/Library/Developer/CoreSimulator.before-cala-personalization。原 24B91014 改由 Xcode 正常注册为 Patchable Cryptex Disk Image，注册显示 Done。

在完整注册的 24B91016s、24B91014 上分别创建全新 Duo，首次启动仍报告 Data Migration Failed。完整注册的 24A94425 首次启动输出 Finished，Cala 可以启动，但苹果写入的 DMLastMigrationResults.success 仍为 false，因此未按修复通过计。这组实验把已经修复的注册错误和仍需解决的迁移错误区分开来。

27.3 beta 2 (24C5049d) 由 Xcode 完整注册。全新 iPhone19,4 在 25 秒后返回 Data Migration Failed，DMLastMigrationResults 为 success=false。独立进度窗口诊断同样返回 unsupported screen class。该测试使用正式版 Xcode 27.2；尚未验证 Xcode 27.3 beta 2 的 Mac 端设备支持组件。27.3 运行时已导出到外盘 RuntimeDownloads，可供该对照复用。
