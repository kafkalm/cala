# Cala 桌面端 · GPUI

[日用前评审与修复](review-8ae6b107.md)　[开发规范](../../crates/cala-desktop/README.md#开发规范)　[对齐 main 的验收报告](main-sync/README.md)　[新旧界面拖动对照](main-sync/index.html)　[上轮报告](transition.html)　[上轮数据](transition-data.json)　[历史总览](index.html)　[性能对比](performance.md)　[UI 还原度](ui.md)　[拖动对照](compare.html)　[复现步骤](../../scripts/desktop/README.md)　[早期调研](../desktop-rendering-research.md)

**当前分支只启动 GPUI。** 桌面代码在 [crates/cala-desktop](../../crates/cala-desktop/README.md)。Core 继续管理工作区、Git 和 Agent 任务。`desktop/` 提供 iOS 包内页面和共用资源。最新消息功能对照为 `main` 的 `17b5fe62`，较早的拖动对照为 `f45f5c9d`，旧报告和旧交付包保留任务起点 `68b9ac73` 的基线。

## 运行

在仓库根目录准备依赖并启动，详见[平台要求](../../scripts/desktop/README.md#构建)。

```sh
npm ci --ignore-scripts --prefix desktop
npm --prefix desktop start
```

启动会连接真实工作区，已有 Core 时会复用该进程。隔离验收请用 [dev.sh ui](../../scripts/desktop/README.md#日常开发)。

要对照 Electron，请用 `git worktree add --detach ../cala-main f45f5c9d` 独立检出。任务起点另有标签 `electron-before-gpui`（`68b9ac73`）。后续合并已改动入口、构建和依赖，单独撤销旧的入口切换提交无法保证恢复完整客户端。正式切换时可将迁移集中在一笔合并提交，回退时先核对主线父提交，再撤销该合并。Git 只回退代码。涉及数据库升级时请使用[升级前的备份](../testing-and-release.md#升级和回退)。

当前 Apple 芯片 Mac 测试包为 0.1.0（440），位于原工作树的 `.cala/delivery/reef-ee0b1850/`。该包包含保存侧聊历史的 Core，已移除浏览器工作区。解压后验证了签名、启动、Core 复用、CLI、任务浏览器和侧聊重启恢复。使用本地临时签名，未公证。

侧聊迁入 Core 之前的[日用前评审](review-8ae6b107.md)对应 `.cala/delivery/reef-cefc936f/` 中的 0.1.0（435）。[此前的对照验收](main-sync/README.md)保留各自的包和报告。

以下是切换前生成的本地交付包，存放在原工作树的 `.cala/delivery/`，不随 Git 分支分发。

| 环境 | 入口 | 注意 |
| --- | --- | --- |
| Apple 芯片 Mac | `Cala GPUI.app` 或 `Cala-GPUI-macOS-arm64.zip` | 本地临时签名，未公证 |
| Linux arm64 | `Cala-GPUI-Linux-arm64.tar.gz` 内的 `bin/cala-desktop` | 在 Ubuntu 24.04 验证，需系统动态库和桌面环境 |
| 查看本次验收 | `Cala-GPUI-architecture-68b9ac73.html` | 单文件，离线查看 |
| 查看所有对照 | `Cala-GPUI-reports.zip` 内的 `index.html` | 先解压整个目录，离线使用 |

启动时优先连接现有的本地 Core。默认地址为 `http://127.0.0.1:4318`。首次启动可能进入配置流程，偏好文件在 `~/.cala/desktop.json`。**用默认配置启动会操作真实工作区。** 旧 Electron 的本地草稿和打开的标签不会自动迁移。从旧 GPUI 升级前完全退出应用，按[升级和回退](../testing-and-release.md#升级和回退)备份数据。新版侧聊历史由执行机 Core 保存。详见[数据归属评审](ownership.md)。

**语音**　GPUI 与 Electron 分开管理模型。测试用 [Whisper.cpp Tiny 量化权重](../../crates/cala-desktop/src/speech.rs) 不随安装包分发。在 Mac 和 Linux 上，重新安装后都通过长度和 SHA-256 检查，文件为 43,537,433 字节。两端用同一段合成中文转写，均把「代码」听成了「代馬」。没有采集麦克风音频，未测试真实对话的识别率。

## 架构

```mermaid
flowchart TB
  E[历史基线 · Electron 68b9ac73] -.对照.-> C
  subgraph G[GPUI 桌面端]
    direction TB
    A[工作区、会话、偏好] <--> B[异步 HTTP 与 WebSocket]
    A --> D[虚拟列表、编辑器、Markdown、终端]
    D --> R[GPUI]
    R --> M[macOS · Metal]
    R --> L[Linux · wgpu]
    A --> W[按需挂载的网页与 PDF]
    W --> W1[macOS · WebKit 与 PDFKit]
    W --> W2[Linux · WebKitGTK 与 Poppler]
  end
  B <--> C[同一版本的 Cala Core]
  C --> T[任务与事件、Git、设备连接]
  C --> P[Agent 与工具进程]
```

- [工作区与事件](../../crates/cala-desktop/src/api.rs)沿用 Core 的接口。任务数据由 Core 管理，客户端负责读取、合并、输入和显示。
- [跨设备访问](../../crates/cala-desktop/src/api/remote.rs)会合并直连和通过中间设备返回的工作区。远端写入回包丢失时先查操作回执，结果未知时保留操作编号供重试。
- [会话](../../crates/cala-desktop/src/transcript.rs)按游标双向补页，用消息标识与屏内位置恢复阅读点。估算正文超过 16 MiB 或 1,024 个消息行时，优先移除屏外完整回合，目标为 10 MiB、640 行以内。这是软限额，单个超大回合、当前可见内容、原图和系统 Web 进程可能超过它。
- [输入与展示](../../crates/cala-desktop/src/conversation.rs)共用桌面资源与翻译。[代码](../../crates/cala-desktop/src/syntax.rs)共用语法库，[图片](../../crates/cala-desktop/src/rich/preview.rs)在行内按显示尺寸解码，放大时读取原图。
- [工具](../../crates/cala-desktop/src/tools.rs)按需打开。网页、HTML 附件和部分交互图表会启动系统 Web 引擎。Core 的任务浏览器另需 Node 和可用的 Chrome 或 Chromium。普通看板无需启动浏览器。
- Linux 有 DISPLAY 时优先使用 X11 或 XWayland。纯 Wayland 下，[网页和 PDF](../../crates/cala-desktop/src/wayland.rs)由 GTK 在离屏窗口绘制，画面变化才更新 GPUI 纹理。网页的中英文纯文本复制、剪切与粘贴通过快捷键衔接。

## 历史对照范围

- **内存**　日常工作优先看窗口可见时的客户端与 Core 合计。锁屏、带网页、带 Agent 和 Linux 软件渲染分别列出。关闭面板后进程留下的缓存也计入。
- **长会话**　按相同滚轮距离下滚，再按消息编号对齐检查换行。两次截图分别计分。首次加载和翻页都核对当前阅读点。
- **交互**　中文输入、失败重试、取消和重启各有独立断言。比如明确取消会清除新建话题草稿。GPUI 进程中断后可以恢复尚未提交的草稿，此项单列。
- **还原度**　报告按场景展示基线、原生截图和整窗差异。时间、进程用量、执行状态等动态信息可能不同。保留未达标的原图和操作记录。

## 重构前的代码量和复用

**GPUI 产品源码有 80,332 行，约是原版的 2.01 倍。** 把副本按相同的目标行宽排版后，差距缩小到 4.4%。这种对照能说明排版的影响，不能直接衡量功能、复杂度或人力。

| 统计口径 | Electron | GPUI | 变化 |
| --- | ---: | ---: | ---: |
| 产品代码行 | 40,037 | 80,332 | +100.6% |
| 副本按 100 列换行 | 77,106 | 80,528 | +4.4% |
| 副本按 80 列换行 | 84,938 | 87,985 | +3.6% |
| 副本按 120 列换行 | 72,666 | 73,986 | +1.8% |
| UTF-8 源文件字节 | 2,023,723 | 2,998,822 | +48.2% |
| 去掉空白后的字节 | 1,713,540 | 1,713,310 | -0.01% |

- **排版**　原版常把多条 CSS 声明或一组 JSX 属性合在一行。仅将原版副本排成 100 列，CSS 就多了 18,871 行，TypeScript 和 TSX 多了 17,547 行。GPUI 大量使用链式布局，单独以 `.方法(` 起行的有 14,950 行。行首缩进比原版多 873,116 字节。
- **新增实现**　原版的[终端图片](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/session/terminalImages.ts)由 xterm 插件处理 Kitty 和 SIXEL。GPUI 在[终端图层](../../crates/cala-desktop/src/terminal/graphics.rs)中维护图像位置、解码和回收。100 列副本中，这部分自有代码分别为 149 和 906 行。两边的第三方库均未计入。
- **表单复用**　[Form](../../crates/cala-desktop/src/forms.rs)按 11 种用途分派，项目、会话和 API 有各自的校验或保存分支。账号、API 和 Slack 共用[输入、回车处理、字段布局、聚焦效果和错误反馈](../../crates/cala-desktop/src/ui/form.rs)。登录、授权和保存仍按各自的 Core 接口处理。
- **迁移成本**　Core、译文、图标和数据协议继续使用。移植时不能直接运行 JSX 组件。原版和 GPUI 并存期间，两份界面都需要维护，仓库净增约 80,170 行原生产品代码。

[逐文件统计](source-lines.csv)依据 `68b9ac73` 的桌面构建入口、样式清单、主进程、预加载和类型引用，Electron 共 281 个文件。GPUI 统计独立 crate 的 `src/`，包含 Mac、Linux 平台适配及两端共用的 Swift 语音、图表运行时、终端配色与图表样式，共 134 个文件。四个共用文件各计入两侧一次，合计 162 行。未计入 Core、第三方依赖、翻译资源、构建与打包脚本、示例、外部测试与 Rust 的 `#[cfg(test)]` 代码块。编入产品源文件的状态观测函数仍计入。

行数使用 cloc 2.06，去掉空行与注释。字节统计保留注释，去空白含字符串内的空格，仅作文本密度参考。排版使用 Prettier 3.9.10 处理网页源码、rustfmt 1.11 处理 Rust，C、Objective-C 和 Swift 保持原样。未改动两端产品的排版。

## 如何读历史结果

以下统计来自重构前的版本。当前构建、增量结果和未复测范围见[增量报告](transition.html)。

**Mac 本轮修复**　以 `68b9ac73` 为准，893 组画面中，目标区域和整窗都达标的从 **859 组增至 875 组**。这轮有 16 组通过了上次没过的检查，没有新增未达标场景。

| 同一组对照 | 上轮 | 本轮 |
| --- | ---: | ---: |
| 目标区域达标 | 868 | 876 |
| 整窗达标 | 877 | 887 |
| 任一项未达标，去重 | 34 | 18 |

重构前按改动复测了 43 个不同流程，更新 217 组 Mac 画面。197 个交互脚本累计通过，当时的构建只复测退出保存相关的 2 个流程和 8 组画面。Linux 的 6 批增量验证覆盖 18 个不同流程，最后一批单独复测 3 个。77 组 Linux 双端截图沿用前版，76 组同时达标。

### 对实际操作的影响

| 操作 | 修前复现 | 修后实测 |
| --- | --- | --- |
| [编辑后立即退出](compare.html#editing) | Mac 关窗或直接请求退出时，Core 仍返回旧内容。 | 关窗和直接退出都读回最后一次修改。冲突时保留编辑器，放弃该文件不影响旁边的差异标签。 |
| [草稿重启](compare.html#again) | 输入后立刻退出会丢失草稿。 | Mac 按 ⌘Q 后重开原文完整。Linux 从开始输入到按 Ctrl+Q，文件用例为 65 毫秒，草稿用例为 85 毫秒，重启后逐字核对成功。这些时间不代表保存耗时。 |
| [新建话题](compare.html#topic-draft-end) | 切回本机时，项目从指定仓库变成「灵感」。⌘⇧Enter 也会触发提交。 | 两个隔离的 Core 上，回切后项目和中文草稿保持不变。Linux 的 Ctrl+Shift+Enter 未提交，Ctrl+Enter 只在原项目创建一个话题和一条任务。 |
| [跨屏选中](compare.html#term-tail) | 240 行编号和「尾声」共 966 字节，Mac 全选只有 146 字节。 | Mac 全选为 966 字节，翻页仍保持。Shift 点击扩选从 3 字节变为 143 字节。Linux 实际复制了前后两个方向的跨页选区和中文宽字。 |
| [终端分栏](compare.html#term-split) | 长按一次分栏快捷键会多开窗格，Shift+PageUp 不移动。 | Mac 每次翻 35 行，连续上下翻页回到原位。Linux 长按后只开一栏，先松修饰键也没有字符漏进新终端。 |
| [API 与账号](compare.html#api-edit) | 地址改变后仍能看到旧密钥的占位符。 | 新地址隐藏旧占位符，换回时恢复。Linux 实测账号、API 和连接器共用的输入框为 38 px，外圈为 3 px。 |

测试覆盖正常退出，没有模拟断电或强制结束进程。终端普通文本选区会裁去行尾填充，显式输入的行尾空格也可能被裁掉。

### 画面对照

**竞赛卡片**　两个会话都已结束时，旧版还显示「工作中」和 0/2。现在[卡片](compare.html?full#topic-fork-result)移到「需要你」，显示实际标题和 2/2。整窗边缘 F1 从 48.9% 升到 95.6%。

| GPUI 修前 | Electron 基线 | GPUI 修后 |
| --- | --- | --- |
| ![修前卡在工作中](screens/fork-before.png) | ![原版进入需要你](screens/fork-reference.png) | ![修后两项完成](screens/fork-after.png) |

**流式回复**　锁屏时，正文已有 36 项，旧版看板仍停在「思考中」。修后[同一阶段](compare.html?full#stream-paused)已显示摘要，整窗边缘 F1 从 84.3% 升到 97.3%。最终收到 72 项和完成回执。这两张裁图来自独立复查，不能用来估算前台刷新延迟。

| GPUI 修前 | GPUI 修后 |
| --- | --- |
| ![旧版只有思考中](screens/board-stream-paused.png) | ![看板收到正文摘要](screens/board-stream-updated.png) |

### Mac 仍有差异的 18 组

[逐项查看 Mac 与 Linux 的 19 组差异](compare.html?review=any)。按实际画面计分，诊断实验不替换任何基准图。

| 场景 | 组数 | 看到的区别 |
| --- | ---: | --- |
| [实时监视器](compare.html#resource-process) | 8 | 数值和排序不同。展开 Cala 后 Electron 5 行、GPUI 2 行，每行均为 30 px，恰好差 90 px。分组菜单文字的横向偏差已从约 8.5 px 降至 0.5 px。 |
| [分栏终端](compare.html#term-deep-first) | 4 | Electron 画面出现两行提示符，GPUI 一行。隔离工作区路径也不同。终端行列、折行与复制单独核对。 |
| [会话](compare.html#long-later)与[终端滚动](compare.html#term-scroll-images) | 2 | 会话下滚 43 次后相差 52 px。仅关闭 Chromium 滚动锚定后，位置一致。终端以 xterm 实际采用的 50 px 步长复查后，边缘 F1 达 99.82%。在对照页切换「诊断」可看原图。 |
| [终端图片恢复](compare.html#term-restored) | 1 | 将终端的单格缩略图放大到 16 × 8 格，Electron 对应区域留白，GPUI 显示原图细节。 |
| [网页预览](compare.html#preview) | 1 | 两次 Electron 采集均观察到加载中止，GPUI 显示本地页面。 |
| [删除账号后回车](compare.html#account-reenter) | 1 | Electron 留在列表，GPUI 回到添加按钮并弹出表单。Linux 复测三次，Electron 打开一次，GPUI 三次都打开。 |
| [计数动画](compare.html?full#count-rise) | 1 | 动画中途取样时，下一张卡的纵坐标不同。目标区域、结束状态与减少动效用例都达标。 |

### 使用范围

**建议试用**　从看板进入长会话，输入中文和代码，查看文件变更，关闭后再打开。Mac 关窗重开会回到全部项目，进入原会话可取回未提交的草稿。

**验证范围**　当时的交付包覆盖 Apple 芯片 Mac 和 Linux arm64。没有交付 Windows 或 x86 构建。

验收只对照任务起点 `68b9ac734ad91ca63d1e658dd47d71c31edd945e` 的 Electron 桌面端。对照使用独立临时工作区和真实 Core。测试协议程序只在脚本中启动，客户端没有演示数据入口。内存报告区分了客户端、Core、Agent 和网页辅助进程，页面分数与整窗分数分开计算。

**“通过”仅代表表中的操作或画面已验证。** 多设备用例在同一台机器上启动独立 Core，验证路由、回执和列表更新。没有代用户登录外部服务、批准真实设备、切换用户主机的输入法或操作真实任务。Linux 使用虚拟机和软件渲染。主流程在 X11 验收，XWayland 验证了内嵌网页，纯 Wayland 验证了网页、图表、PDF 和中英文剪贴板。拼音候选窗在 Sway 1.10.1 可用，1.9 未显示，见 [Sway 维护者说明](https://github.com/swaywm/sway/issues/8276)。纯 Wayland 的 [Cala Bot 全局快捷键](../../crates/cala-desktop/src/application/portal.rs)走系统 [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) 和 [XDG 按键规范](https://specifications.freedesktop.org/shortcuts/latest/)。隔离 D-Bus 测试覆盖绑定、撤销、恢复和重复触发。未实测真实桌面授权及跨应用抢焦点。系统未提供或未允许时保留窗口内快捷键。实体 Linux GPU、其他架构、商业签名和长期稳定性仍需独立验证。
