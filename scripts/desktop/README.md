# GPUI 桌面端复现

[交付说明](../../docs/desktop-gpui/README.md) · [交互测试列表](check.cjs) · [验收区域](ui_scenes.py) · [统计口径](screen_metrics.py)

以下命令从仓库根目录运行。GPUI 使用独立的 Cargo 工作区和锁文件，Core 的构建和发布流程不依赖图形工具链。指定同一个 `target` 目录供打包脚本取用。构建客户端需要 Rust、Node、npm 和各平台工具链，报告还需要 Python 3、NumPy、Pillow 和 LittleCMS。第一次构建会下载锁文件内的依赖。脚本将测试数据写到 `.cala/qa`，每次启用临时用户目录、独立工作区、随机端口上的真实 Core。不要向脚本提供生产凭据。图形脚本串行使用独立桌面，窗口会自动关闭。

macOS 的 GPUI 自动化用例默认在隐藏窗口运行，保留原生渲染和应用内事件，不激活测试窗口。验证真实前台焦点或可见性时可显式设置 `CALA_TEST_BACKGROUND=0`。交互式调试仍会打开窗口。

## 日常开发

从 [GPUI 模块地图](../../crates/cala-desktop/README.md) 找到改动入口。安装平台依赖和 Node.js 22.13+，然后运行以下命令。

```sh
npm ci --ignore-scripts --prefix desktop
bash scripts/desktop/dev.sh check
bash scripts/desktop/dev.sh run
```

`run` 会复用本机 Core，连接真实数据。`build` 只编译。开发版默认启用 Rust 增量编译。语音助手使用可用的 macOS 26 或更新 SDK。

```sh
bash scripts/desktop/dev.sh list
bash scripts/desktop/dev.sh test
bash scripts/desktop/dev.sh test attachment:: forms::creation::
bash scripts/desktop/dev.sh ui drafts/topic creation/pending side
bash scripts/desktop/dev.sh ui creation/fork
bash scripts/desktop/dev.sh diff creation/fork
```

`ui` 为每个指定场景启动隔离 Core，结果写入 `.cala/qa/native/`。也可用 `CALA_TEST_OUTPUT` 指定父目录。已有构建可直接执行 `node scripts/desktop/check.cjs 组名/用例名`。日常命令默认 debug，`PROFILE=release` 使用发布版。Linux 的可选用例按驱动能力过滤，图像对照见 [Linux 验收](#linux-验收)。

macOS 的 `diff` 读取同一目录中已通过的原生用例，核对存档的 Electron 参照图像素哈希，按既有整窗和目标区域门槛打分。结果在 `$CALA_TEST_OUTPUT/native/comparison.json`，默认目录为 `.cala/qa/native/`。单独列出没有参照的截图。纯交互用例没有视觉分数，Core 不一致时结果只供本地诊断。

日常检查不加载 Electron。下方正式比对会核查参照提交、资源、运行时和 Core 的哈希。若本工作树已改译文、Electron 或 Core，请用单独的 `68b9ac73` 检出构建参照，保留原校验。

## 构建

日常构建只需要当前分支。仅在重新采集 Electron 基线时，才需要下面的独立检出。

GPUI 用 [gpui-cargo.sh](gpui-cargo.sh) 构建。脚本核对 `Cargo.lock` 中的校验和，在本工作树 `target/` 下解包 `gpui-base 1.1.0` 并应用[文字布局补丁](editor-precision.patch)，通过 Cargo 路径覆盖生效。它保留自动增长输入框的半像素行高，调整 macOS 插入光标和中文字体选择，补偿 Markdown 连续段落累积的行高舍入误差，并按可见文字高度绘制搜索背景。macOS 还会为 `gpui_platform_apple 0.3.0` 应用[渲染补丁](macos-text.patch)，让 500 字重匹配系统 Medium，保留灰度抗锯齿并关闭额外增粗。Metal 放大图片时，采样范围限定在图片最外层像素中心，避免混入图集中相邻图片的颜色。[键盘焦点补丁](macos-input.patch)在 macOS 把键盘焦点退回窗口时，先恢复 GPUI 视图的焦点，再分发当前按键。脚本不改 Cargo 公共缓存内的源码。安装包带上游 Apache 许可证及变更补丁。直接运行普通 Cargo 会用到原版编辑器，无法重现草稿的排版测试。macOS 通过 [Cargo 工作区脚本](../../.cargo/workspace-rustc)恢复 Rust 工具链动态库搜索路径，避免发布版本剥离符号时找不到 LLVM。

先执行 `npm ci --ignore-scripts --prefix desktop` 和 `npm ci --prefix crates/cala-core/browser`。原生应用构建时读取翻译、图标、表情和 Mermaid 资源。Core 可单独通过 Cargo 构建。连接器使用仓库内已有的产物。

```sh
bash scripts/desktop/dev.sh test workspace::queries:: workspace::sync::
cargo build --release --locked -p cala-core --bin cala-core
bash scripts/desktop/gpui-cargo.sh build --release --locked --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --bin cala-desktop
```

- macOS 需要 Xcode、Swift 和 Clang。运行 `sh scripts/desktop/package-mac.sh`，再用 `node scripts/desktop/smoke.cjs` 连续启动三次。版本取自桌面端的 Cargo 清单，构建号默认使用 Git 提交计数。浅克隆或源码包构建时用 `CALA_BUILD_NUMBER` 指定递增的构建号。包内的 Apple Speech 助手使用仓库已有的 Swift 程序。
- Linux 需要系统 C/C++ 工具链、Clang、CMake、pkg-config、ALSA、OpenSSL、fontconfig、X11/XCB、xkbcommon、Wayland 和 Vulkan 开发包。嵌入预览需要 WebKitGTK 4.1、GTK 3、Poppler GLib、JSON-GLib 和 XComposite。运行 `sh scripts/desktop/package-linux.sh` 会检查动态库。测试机安装了 Noto CJK、Noto Color Emoji 和 DejaVu 字体。
- 用 `node scripts/desktop/bootstrap.cjs` 验证发布包在空数据目录自行启动 Core、调用 CLI、重开复用和清理。Mac 与 Linux 均可用 `CALA_TEST_DESKTOP_BIN` 指向解压后的桌面可执行文件，后者优先于 `CALA_X11_TEST_BIN`。额外设置 `CALA_CHROMIUM_BIN` 指向本机 Chrome 或 Chromium，可验证 Core 驱动本地页面填表、点击和截图。

## 追平 main 的增量验收

[本轮结果和限制](../../docs/desktop-gpui/main-sync/README.md)单独记录在 `main-sync`。只要核对归档的 105 组画面，运行下面一行即可。传入场景名只校验选中的图，默认校验所有图像的 RGB 哈希并重新算分。

```sh
python3 -B scripts/desktop/recheck-main.py fullscreen-menu history-copy agents-detail
```

需要复测界面时，选择受影响的用例。下例只测工具菜单和文件树，包含焦点、宽度和偏好。Mac 在解锁状态运行。使用与截图一致的「始终」滚动条。各组脚本自动开关独立实例，请串行运行。

```sh
export CALA_TEST_OUTPUT="$PWD/.cala/qa/main-review" CALA_TEST_SCROLLBARS=Always
bash scripts/desktop/dev.sh ui fullscreen/rail fullscreen/tools fullscreen/preferences
```

需要刷新 Electron 参照时，在单独目录准备 `main` 桌面。测试脚本和 Core 仍取当前工作树。两份代码使用相同的假名项目和真实隔离 Core，参照应用不会随 GPUI 打包。

```sh
ref=$(mktemp -d)
git archive 17b5fe62 | tar -x -C "$ref"
export CALA_REFERENCE_DESKTOP="$ref/desktop"
npm ci --prefix "$CALA_REFERENCE_DESKTOP"
npm --prefix "$CALA_REFERENCE_DESKTOP" run build:desktop
npm ci --prefix crates/cala-core/browser
node scripts/desktop/fullscreen-test.cjs reference
python3 -B scripts/desktop/recheck-main.py --raw "$CALA_TEST_OUTPUT" fullscreen-menu fullscreen-document
```

分叉和转发使用 `17b5fe62` 的 Electron 参照。只选受影响的用例运行。性能测试需要先构建 Release 版 Core 和 capture。单独输出内存数据，避免覆盖历史场景。

```sh
bash scripts/desktop/dev.sh ui fork-turn/case forward/send forward/draft
bash scripts/desktop/dev.sh ui forward/create forward/start forward/excerpt forward/queue forward/upload forward-list/many
node scripts/desktop/fork-turn-test.cjs reference
node scripts/desktop/forward-test.cjs reference
node scripts/desktop/forward-list-test.cjs reference
CALA_TEST_OUTPUT="$PWD/.cala/qa/forward-memory" node scripts/desktop/forward-list-test.cjs memory
```

下表给出其他场景的命令参数。左列传给 `bash scripts/desktop/dev.sh ui`，右列接在 `node scripts/desktop/` 后。每次只跑需要的一行，分开的命令分别执行。截图名和用例对应关系见 [ui.json](../../docs/desktop-gpui/main-sync/ui.json)。

| GPUI 用例 | 参照脚本及参数 |
| --- | --- |
| `topic/heading` | `references.cjs --run heading` |
| `topic/menu` | `references.cjs --run card` |
| `topic/counts` | `topic-test.cjs counts`，仅采参照时在 `node` 前加 `REFERENCE_ONLY=1` |
| `fullscreen/search` | `fullscreen-test.cjs searchReference`，三条会话，含筛选和清空 |
| `rail/directory` | `rail-test.cjs reference`，120 条会话的全屏目录 |
| `topic/directory` | `references.cjs --run directory`，目录弹窗、循环选择、执行与重开 |
| `history-actions/tree` | `history-actions-test.cjs reference` |
| `history-actions/history` | `history-actions-test.cjs historyReference` |
| `archive/retention` | `references.cjs --run sessionTrash` |
| `requests/question requests/approval` | `references.cjs --run req` |
| `native-agents` | `native-agents-test.cjs reference` |
| `schedules/botInterval schedules/sessionInterval` | `schedules-test.cjs reference` |
| `configuration/change` | `references.cjs --run moreConfig` |
| `configuration/context` | `configuration-test.cjs reference` |
| `radar/sources` | `references.cjs --run radar` |
| `feishu` | `feishu-test.cjs electron` |

`feishu` 需要本地构建的连接器，测试止于账号授权前。`native-agents` 通过测试提供方上报事件，再从真实 Core 读取，验证与 Cala 子会话的区别。分屏另有 `related/split` 和 `related/filePending`。后者等临时工作区实际完成改名后，延迟响应至子会话取得焦点。

### 复测内存

改全屏和搜索时，单独跑 `rail-test.cjs memory`。它在一个话题中准备 120 条会话，用同一个临时 Core，轮换两个客户端的启动顺序。分别停在项目看板、全屏与文件树、筛出 10 项和返回看板四个位置，每次等待 2.1 秒，再用 `footprint` 采样。测内存的进程不截图。改会话渲染时再跑后面的 120 轮长对话脚本。

参照目录沿用上面的设置。打开会话测试和隐藏窗口测试都用 Release。独立脚本需要不同输出目录，`performance.json` 在各自目录下覆盖写入。

```sh
cargo build --locked --release -p cala-core --bin cala-core
bash scripts/desktop/gpui-cargo.sh build --locked --release --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --example capture --bin cala-desktop
export PROFILE=release TRIALS=3 TURNS=120
CALA_TEST_OUTPUT="$PWD/.cala/qa/main-directory" node scripts/desktop/rail-test.cjs memory
export CALA_TEST_OUTPUT="$PWD/.cala/qa/main-memory"
node scripts/desktop/performance.cjs
python3 -B scripts/desktop/recheck-main.py --raw "$CALA_TEST_OUTPUT" long
CALA_TEST_OUTPUT="$PWD/.cala/qa/main-hidden" node scripts/desktop/background-memory.cjs
CALA_TEST_OUTPUT="$PWD/.cala/qa/main-history" DIFFERENT=8 HISTORY_TURNS=4 PASSES=3 CLOSE_MS=20000 TRIALS=1 node scripts/desktop/history-memory.cjs
```

本轮机器锁屏。为驱动可见状态下的轮询，交互、长会话和历史切换测试给 GPUI 采集进程设置了 `CALA_TEST_DISPLAY=active`，只在采集进程内发送唤醒和解锁事件。独立隐藏窗口测试移除该变量，不启动 Playwright。正常前台复测时保持环境变量未设置，先核对原始数据中双方的焦点与可见性。焦点不一致时不要换算前台节省比例。

## 重新采集历史参照

下方双端比对使用任务起点 `68b9ac734ad91ca63d1e658dd47d71c31edd945e` 的 Core、桌面和锁文件。当前分支已移除 Electron。只在需要新参照时，准备独立工作树，将 GPUI 和测试脚本放入其中。

```sh
git worktree add --detach ../cala-electron-reference electron-before-gpui
git archive HEAD crates/cala-desktop scripts/desktop scripts/fixtures scripts/readme scripts/smoke_bot_native.py | tar -x -C ../cala-electron-reference
cd ../cala-electron-reference
npm ci --prefix desktop
npm ci --prefix crates/cala-core/browser
```

按上节命令构建两端共用的 Core 和 GPUI，再按平台执行比对。保留基线校验，避免将当前的 Core、页面或依赖与旧版本混用。普通增量测试直接在开发工作树运行 `dev.sh ui`，可用 `dev.sh diff` 复用归档图片。

## Mac 增量验收

日常改动按受影响的流程选案例，失败后只复查对应条目。已有采集目录中的其他结果和每次失败记录会保留。先运行 `node scripts/desktop/check.cjs --compare --list` 查看案例名。只改 GPUI 时可复用同一参照提交和环境的 Electron 截图。

例如改动长标题和定时任务的时区选择后，已构建发布版的工作树可直接运行以下两组。

```sh
export PROFILE=release CALA_TEST_SCROLLBARS=Always CALA_TEST_BASELINE=68b9ac73
export CALA_TEST_OUTPUT="$PWD/.cala/qa/mac-68-release"
CALA_TEST_AX=1 node scripts/desktop/check.cjs --compare topic/titleTip bot/zone
```

只有改动影响长会话时，才需要相应的内存和补页测量。以下命令用不同的目录保存增量采样。万事件用例只测一轮，保留 20 次开关和 60 秒静置。

```sh
export BENCH_DIR="$PWD/.cala/qa/increment15"
CASES="chat paging capacity" CAPACITY_TRIALS=1 EVENT_COUNTS=10000 bash scripts/desktop/bench.sh
cp "$BENCH_DIR"/chat/{binaries.sha256,performance.json,baseline.json,electron-long.png,native-long.png} "$CALA_TEST_OUTPUT/"
```

之后的看板、会话和终端改动只复测对应内存。在保留上面输出的前提下，另建目录，避免覆盖补页和万事件样本。两项滚动诊断只更改各自的测试窗口或输入步长，单独存图。只复查其中一项时仅运行对应命令。

```sh
BENCH_DIR="$PWD/.cala/qa/increment26" CASES="chat board terminal" TRIALS=3 bash scripts/desktop/bench.sh
node scripts/desktop/scroll-control.cjs history
CALA_TEST_AX=1 node scripts/desktop/scroll-control.cjs terminal
```

Mac 本轮复测 43 个流程，更新 217 组正式画面。其余 Mac 截图和 Linux 的 77 组对照沿用前版。所有 Mac 批次使用相同的 Electron 和 Core。下面按本工作树已有的采集目录重建报告，每个 Linux 补丁目录独立校验解压包、交互和画面。新建测试目录时只传入实际保留的批次。

```sh
python3 -B scripts/desktop/ui-report.py --input "$CALA_TEST_OUTPUT" --refresh \
  --reuse-capture 192c847ec42a7d18fb87f688d7b059d8d151d9f3cd4c612b7b5cb8ad0d7ee58b \
  --patch-capture f54faddbfaaf0d4b37afc15df22817f4db7cfc7189ae3a915a0fd7eeef7c5d7f \
  --patch-capture e36127918659f03cae2ae16e3dc0d38b51859b88212e0673e45cff89a2a606de \
  --patch-capture 415fc31ff0835b55eefe1f704955c910103fcf0e14a1e7bce8624cfd84e17a42 \
  --patch-capture 68740deebe8ec7dbff40e4a55ab29d0bc963e269e070bd28f5dad5bf46a99885 \
  --patch-capture e6d254cb79205ada1668cae990101b15f2c8b2bd7a92eec0786578998a263164 \
  --patch-capture 0985fbf06fa44af68022cc4419bf49b2d6df721f2e3cc9ffb36ebc107493fbc7 \
  --patch-capture 7fb255016605e6620411627fa3f1eb120017963cd2a6f4538aee2f49288d6a77 \
  --patch-capture 4d4be8b24e09091c76414c34393cd4c168dc83b596ccf0e520881b95c32aa804 \
  --scroll-controls .cala/qa/scroll-control \
  --linux-patch .cala/qa/linux-inc21 \
  --linux-patch .cala/qa/linux-inc22 \
  --linux-patch .cala/qa/linux-inc23 \
  --linux-patch .cala/qa/linux-inc24 \
  --linux-patch .cala/qa/linux-inc25 \
  --linux-patch .cala/qa/linux-inc26
python3 -B scripts/desktop/ui-report.py --verify --only long-later term-scroll-images resource-menu
python3 -B scripts/desktop/performance-report.py --input "$BENCH_DIR" --incremental .cala/qa/original-results \
  --foreground .cala/qa/pace68 --packages .cala --agents .cala/qa/agent-clean/agents.json \
  --icons .cala/qa/icon-releases.json --mip-ab .cala/qa/mip-ab --photo-ab .cala/qa/large-ab \
  --source-ab .cala/qa/source-baseline .cala/qa/source-shared --followup .cala/qa/increment26
node scripts/desktop/report.mjs
```

`--reuse-capture` 指向首次构建，`--patch-capture` 逐次列出后续补丁。更换构建后只列出仍有用例使用的哈希。保留原始 `checks.json` 和截图。首次汇总、替换原版或更新评分口径时，去掉 `--refresh` 并用 `--linux` 传入对应的双端采集目录。本轮基础目录为 `.cala/qa/linux-ui-v10`。只在需要复算所有图时使用不带 `--only` 的 `--verify`。

只追踪后台看板预览时，用独立目录运行以下命令。两次采样之间含截图和调度开销，不能用它估算前台延迟。

```sh
CALA_DESKTOP_BENCH=1 CALA_TEST_AX=1 CALA_TEST_STREAM_TIMING=1 \
  CALA_TEST_OUTPUT="$PWD/.cala/qa/stream-probe" node scripts/desktop/messaging-test.cjs streaming
```

## 首次建立 Mac 基线

两端用同一套进程参数固定滚动条，避免切换鼠标或触控板改变布局。设置 `CALA_TEST_SCROLLBARS=Always` 常驻，`WhenScrolling` 悬浮，不设则跟随系统。只影响本次进程，不修改系统偏好。参照采集会记录实际占宽，GPUI 日志记录是否悬浮。

```sh
bash scripts/desktop/gpui-cargo.sh build --release --locked --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --example capture
export PROFILE=release CALA_TEST_SCROLLBARS=Always CALA_TEST_BASELINE=68b9ac73
export CALA_TEST_OUTPUT="$PWD/.cala/qa/acceptance"
node scripts/desktop/references.cjs
CALA_TEST_AX=1 node scripts/desktop/check.cjs --compare
bash scripts/desktop/bench.sh
cp .cala/qa/benchmarks/chat/{performance.json,baseline.json,electron-long.png,native-long.png} "$CALA_TEST_OUTPUT/"
python3 -B scripts/desktop/ui-report.py --input "$CALA_TEST_OUTPUT"
python3 -B scripts/desktop/ui-report.py --verify
python3 -B scripts/desktop/performance-report.py --input .cala/qa/benchmarks
node scripts/desktop/report.mjs
node scripts/desktop/report-test.cjs
python3 -B scripts/desktop/package-reports.py
```

[基线校验](baseline.cjs)默认固定任务起点 `68b9ac73`，逐项核对桌面、Core、资源和锁文件。Linux 与 Mac 需使用同一 Git 提交。报告比较两边的源码树和 Electron 版本，并按平台单独验证可执行文件。采集前后校验 Core、Electron 运行库和页面包的 SHA‑256。重新测其他提交时显式设置 `CALA_TEST_BASELINE`，并使用新的输出目录。两份报告都从采集记录读取提交号，跨版本混用会中止生成。

`references.cjs` 用 Playwright 操作 Electron。`check.cjs` 驱动 GPUI 的 `examples/capture.rs`，使用和正式应用相同的窗口、视图和网络代码。两者都支持 `--list`，可传入条目名，例如 `node scripts/desktop/check.cjs --compare creation/draft creation/files`。单组补跑会保留前一次状态，生成报告前核对同批构建哈希。桌面端按自身缩放绘制，测试 Mac 需要 2× 屏幕和 1440 × 868 内容区。窗口不可见时无法验证显示回调节奏，报告将明确记录。采集不要与编译、其他性能测试或用户的日常操作并行。

[键盘和辅助功能用例](preferences-test.cjs)直接调用测试窗口的 AppKit 辅助功能树，验证按钮操作、开关状态、Tab 顺序和对话框及会话关闭后的焦点。语言测试反复切换七种语言，覆盖矮窗口中的菜单滚动、首尾回绕及重启持久化。无需操作系统全局辅助权限，不能代替 VoiceOver 实机走查。

终端用 `stty size` 实测三种栏宽，并在 240 行连续编号里核对读到的首行。xterm 的 `scrollableElement.ts` 按每格 50 px 换算。[Chromium 自动化事件](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/content/browser/devtools/protocol/input_handler.cc)会设置滚轮刻度，[Mac 转换逻辑](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/components/input/web_input_event_builders_mac.mm)区分精细滚动和机械滚轮。源码链接只用于解释机制。对照时同时记录 Electron 事件的 `deltaY` 和 `wheelDeltaY`。每次 50 px 的等距测试和每次 86 px 的图像测试独立报告，不据此推断真实触控板惯性。

创建隔离工作区时，如果 Git 恰好读到其他工作树尚未写完的 `commondir`，脚本丢弃该次工作区，另建一次并记录次数。已启动客户端的动作不会自动重放。整组手动重跑保留历次状态和构建标识。

[多设备用例](remote-test.cjs)只连接本次建立的本地 Core，覆盖直连、经中间 Core 访问第三台、丢失回执后手动重试和打开菜单时工作区列表发生变化。它们不依赖外部设备或服务。

`bench.sh` 默认跑完整组。`CASES=board` 只跑 20 个项目与 1,000 个 Topic 的对比，`CASES=capacity` 只跑重复进出长会话。`CASES=history` 轮流查询 30 个独立会话 3 遍，最后静置 300 秒。`BENCH_DIR` 可以为不同构建保留独立的原始数据。只允许同一组二进制共用一次验收目录。报告打包脚本仅收录离线入口、对照工具、两份数据文件和它们引用的图，不收录原始采集目录。

若主测遇到锁屏，可以在显示器可见时另跑 `CASES="chat pace work" BENCH_DIR=.cala/qa/visible bash scripts/desktop/bench.sh`，将 `--foreground .cala/qa/visible` 传给性能报告脚本。每批保留独立的构建记录。帧间隔仅对照两端均处于前台的配对轮次。

对照组使用仓库测试程序生成可复现的任务事件。Agent 内存测试需要本机 Codex CLI，模型协议由临时回环端点响应。单测 Core 和 Agent 用 `python3 -B scripts/desktop/agents-memory.py --output .cala/qa/agents.json`，默认等满 600 秒。通过 `--agents .cala/qa/agents.json` 纳入性能报告。图标、源码和图片内存的前后对照另需两版构建的记录，见 `performance-report.py --help`。若写到已有报告目录，先保留历史报告和数据，或通过 `--out` 另选目录。

### 复查交互

- `CALA_TEST_AX=1 node scripts/desktop/check.cjs --compare bubble history/default history/reduced history/retry` 复查字号、自动换行、手动换行、滚动距离、重开位置和 503 重试。Electron 对应 `longHistory`、`longReduced`。对原版追加 `CALA_TRACE_WHEEL=1` 会记录每次滚动的输入和 scrollTop。
- `node scripts/desktop/references.cjs agentUnavailable installInfo` 和 `CALA_TEST_AX=1 node scripts/desktop/check.cjs --compare agents/unavailable install-info` 验证临时 ACP 命令移走后的操作，以及安装说明的悬停、固定、关闭、批量命令。仅移动测试目录里的符号链接，不运行安装命令。
- Mac 的 Electron 组合输入通过 Chromium 输入接口，GPUI 通过 AppKit。两端各测 100 轮后发送一条消息。GPUI 另比对标记文本范围和实际下划线。该项不覆盖系统候选框。

## Linux 验收

X11 测试会移动鼠标、输入、改写剪贴板和关闭自测窗口，只在独立的测试显示器上执行。使用独立 Ubuntu 24.04 虚拟机，安装 Xvfb、Openbox、xdotool、x11-utils、x11-apps、XTest、XRandR、Mesa Vulkan、dbus-x11、zsh、fcitx5 中文插件与 GTK 前端、Python GTK 3 和 Pillow。输入法测试配置美式键盘和拼音，默认输入法设为 pinyin。下例假定专用 Xvfb 已经在 `:93` 以 1664 × 1040、24 位色运行，Openbox 已启动。

```sh
export DISPLAY=:93 CALA_X11_TEST_DISPLAY=:93
export PROFILE=release SHELL=/bin/zsh
export CALA_X11_TEST_BIN="$PWD/.cala/delivery/Cala-GPUI-Linux-arm64/bin/cala-desktop"
export LIBGL_ALWAYS_SOFTWARE=1 GPUI_ALLOW_SOFTWARE_RENDERING=1
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CALA_TEST_OUTPUT="$PWD/.cala/qa/linux-ui"
CASES="ime composition caret web memory terminal hotkey pdf chart wide scale theme drop focus picker find reader patch approval layout race syntax selection setup accounts grid extensions" bash scripts/desktop/linux-check.sh
CALA_X11_VM_PSS=1 CALA_X11_REFRESH=60 TRIALS=3 CASES="stream pixel motion" CALA_TEST_OUTPUT="$PWD/.cala/qa/linux" bash scripts/desktop/linux-bench.sh
```

解压新包后在同一隔离显示器上检查受影响的交互。把 `CALA_X11_TEST_BIN` 指向解压出的可执行文件，确保 `target/release/cala-core` 与包内 Core 一致。报告会核对每一组程序哈希、执行记录和图像断言。图表展开后鼠标悬停在内嵌页面，先测 Esc 关闭搜索，再分别点击页面外侧和页面内的按钮。

```sh
CASES="chart web pdf resources caret theme" CALA_TEST_OUTPUT="$PWD/.cala/qa/linux-inc21" \
  bash scripts/desktop/linux-check.sh
```

以下 12 个增量流程由 `--incremental` 自动创建独立的 Xvfb 显示器。只传受影响的用例名。例如退出和终端扩选改动可一起复测。

```sh
CALA_TEST_OUTPUT="$PWD/.cala/qa/linux-inc26" bash scripts/desktop/linux-check.sh \
  --incremental "$PWD/.cala/delivery/Cala-GPUI-Linux-arm64" quick-editor quick-quit terminal-extend
```

| 改动 | 可选用例 |
| --- | --- |
| 账号和表单 | `accounts`、`provider`、`connector`、`topic-host` |
| 保存和重启 | `quick-editor`、`quick-quit` |
| 键盘和鼠标 | `terminal-page`、`terminal-alt`、`terminal-split`、`terminal-modifiers` |
| 选中与复制 | `terminal-clipboard`、`terminal-extend` |

X11 中 `CASES="drop focus"` 会用外部窗口拖入 3 个再追加 5 个文件，关闭重启、核对顺序，移除 2 个后明确取消，检查新建话题已清空。项目名与输入框内容在取消前读回。同一输出目录适用于同一构建的分组复测，报告会逐组检查二进制哈希。安装命令仅在独立测试显示器上复制，按字节和 Core 原文核对。

### Linux 原生 Wayland 与 XWayland

纯软件渲染只用于复现实验。另装 Weston 和 XWayland。使用独立的 Xvfb 桌面，从外层控制嵌套合成器。纯 Wayland 组会删掉客户端的 DISPLAY，并核查启动进程的环境变量。下面的两组各在对应的专用 Xvfb 内运行，保持原有发布包路径和输出目录。

```sh
# 1× 使用 :93 的 1664 × 1040 显示器。2× 另起 :95 的 3300 × 2048 显示器和 Openbox。
check_wayland() {
  (
    export DISPLAY="$1" CALA_X11_TEST_DISPLAY="$1" CALA_TEST_WESTON_SCALE="$2"
    export XDG_RUNTIME_DIR="$(mktemp -d)" WAYLAND_DISPLAY=wayland-cala
    weston --backend=x11-backend.so --renderer=pixman --shell=kiosk-shell.so --no-config -i 0 \
      --width=1440 --height=868 --scale="$2" --socket="$WAYLAND_DISPLAY" &
    compositor=$!
    trap 'kill "$compositor" 2>/dev/null || true; wait "$compositor" || true; rmdir "$XDG_RUNTIME_DIR" 2>/dev/null || true' EXIT
    sleep 2
    CALA_TEST_PURE_WAYLAND=1 CALA_TEST_OUTPUT="$CALA_TEST_OUTPUT/wayland" CASES="$3" bash scripts/desktop/linux-check.sh
  )
}
check_wayland :93 1 "web pdf chart wide portal"
check_wayland :95 2 webclip
```

`portal` 使用 python3-dbus、python3-gi 和 gdbus。在 dbus-run-session 私有总线上运行[协议测试端](portal-test.py)，验证系统撤销后不再响应、恢复后可打开 Bot、其他会话的信号不会触发。该测试不授予系统权限，也不证明实际合成器会把焦点交给窗口。

另开带 --xwayland 的 Weston，外层 :93，尺寸 1570 × 982，保持默认桌面 shell。用同一输出目录运行 linux-check.sh，指定外层 CALA_TEST_WESTON_DISPLAY、内层 DISPLAY 和 CALA_X11_TEST_DISPLAY、对应的 WAYLAND_DISPLAY 和 XDG_SESSION_TYPE=wayland。只使用 Weston 日志里本次创建的内层显示器。跑完后停止该实例。

纯 Wayland 的中文候选窗另用一轮 Sway 1.10.1、wlroots 0.18.2、Fcitx 5.1.7 和 wl-clipboard。用上面的 :93、默认 100 轮和同一发布包，先退出 Weston。运行 `bash scripts/desktop/wayland-ime.sh`，可以用 `SWAY_BIN` 指定 Sway 可执行文件。脚本创建独立合成器，退出后停止它。外层 xdotool 只控制合成器窗口，客户端和 Fcitx 均无 DISPLAY。读回候选框边缘与预编辑下划线、用 wl-paste 核对撤销与重做结果，最后比对 Core 收到的消息。Sway 1.9 实测无可见候选框，见 [1.9 源码](https://github.com/swaywm/sway/blob/1.9/sway/input/text_input.c) 和 [1.10 源码](https://github.com/swaywm/sway/blob/1.10/sway/input/text_input.c)。

把两组测试目录复制到报告机器，给 ui-report.py 传 --linux .cala/qa/linux-ui，给 performance-report.py 传 --linux .cala/qa/linux，然后重新校验。原始测试目录可能含临时配对凭据，只分发报告目录。

## 单独验证本地转写

常规 Rust 单元测试跳过模型下载和需要音频的转写测试。显式验证时，把合成的 16 kHz 单声道、小端有符号 16 位 PCM 样本放在 `.cala/qa/synthetic.pcm`，内容包含「你好」或「中文」。仅在需要下载公开 Tiny 模型时执行第一条测试命令。已有对应权重可直接放在 `$CALA_DATA_DIR/speech/ggml-tiny-q8_0.bin`，按 [内置参数](../../crates/cala-desktop/src/speech.rs) 核对 SHA-256。测试只检查关键词，不代表整句准确率。

```sh
export CALA_DATA_DIR="$PWD/.cala/qa/audio-test" CALA_TEST_SPEECH=tiny CALA_TEST_PCM="$PWD/.cala/qa/synthetic.pcm"
bash scripts/desktop/gpui-cargo.sh test --locked --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --lib -- --ignored install_tiny
bash scripts/desktop/gpui-cargo.sh test --locked --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --lib -- --ignored --nocapture local_transcription
```

## 按交付包复验

Mac 与 Linux 在各自的系统解压本次构建，使用全新目录，保留归档文件。以下命令从仓库根目录执行。设置 `CALA_CHROMIUM_BIN` 为系统已有的 Chrome 或 Chromium 可执行文件路径。Linux 沿用前文的隔离显示器和图形环境。

```sh
stage=$(mktemp -d "$PWD/.cala/qa/stage.XXXXXX")
if [ "$(uname -s)" = Darwin ]; then
  ditto -x -k .cala/delivery/Cala-GPUI-macOS-arm64.zip "$stage"
  codesign --verify --deep --strict "$stage/Cala GPUI.app"
  export CALA_TEST_DESKTOP_BIN="$stage/Cala GPUI.app/Contents/MacOS/cala-desktop"
  export CALA_TEST_OUTPUT="$PWD/.cala/qa/packaged-mac"
  node scripts/desktop/bootstrap.cjs && node scripts/desktop/smoke.cjs
else
  tar -xzf .cala/delivery/Cala-GPUI-Linux-arm64.tar.gz -C "$stage"
  export CALA_TEST_DESKTOP_BIN="$stage/Cala-GPUI-Linux-arm64/bin/cala-desktop"
  export CALA_TEST_OUTPUT="$PWD/.cala/qa/packaged-linux"
  dbus-run-session -- node scripts/desktop/bootstrap.cjs
fi
```

Mac 另做一次不连接 UI 驱动的对照。关闭其他压力测试，保留上一段的 `CALA_TEST_DESKTOP_BIN` 及解压目录。运行 `CALA_TEST_SCROLLBARS=Always CALA_TEST_OUTPUT="$PWD/.cala/qa/runtime" node scripts/desktop/runtime-memory.cjs`。汇总时在 `--packages .cala` 后加 `--runtime .cala/qa/runtime/runtime.json`，校验交付程序、Core 和采集程序的 SHA-256。该组的直接启动只覆盖看板，不控制用户键盘、鼠标或打开中的会话。

要测桌面程序与 Agent 同时运行时的总占用，保留上面的 Mac 环境变量。以下脚本每轮为两端分别启动临时 Core、桌面程序和真实 Codex 进程，轮换先后顺序。每组 1 路和 6 路响应各保持 10 秒，等 600 秒回收后再恢复原会话。驱动器只在本机转发请求、检查工作区刷新并枚举进程。内存统计排除驱动器和本地模型协议端点。

```sh
export CALA_TEST_SCROLLBARS=Always
python3 -u -B scripts/desktop/agents-memory.py --with-desktops --trials 3 --output .cala/qa/agent-together.json
python3 -B scripts/desktop/performance-report.py --input .cala/qa/benchmarks --packages .cala \
  --runtime .cala/qa/runtime/runtime.json --with-desktops .cala/qa/agent-together.json
```

把两端的 `packaged-mac` 和 `packaged-linux` 测试目录放在同一个 `.cala/qa/` 下，压缩包放在 `.cala/delivery/` 下。给 `performance-report.py` 加 `--packages .cala` 会校验包内客户端与 Core 的 SHA-256。两个压缩包都必须与验收时的文件一致。核心启动计时从启动进程开始，到健康检查成功结束。Mac 另取三次启动 3.2 秒后的物理占用。

Linux 性能脚本中 `stream` 测流式输出，`pixel` 取屏幕像素判断滚动反馈，`motion` 比较首次和再次打开同一会话。要重做改动前后对照，用同一显示器参数和各自的打包程序分别跑 `CASES=motion`，在性能汇总时传 `--motion-ab 旧结果目录 新结果目录`。不同渲染器的结果单列，不把软件渲染帧耗时当作硬件 GPU 指标。
