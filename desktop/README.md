# Cala 桌面前端

第一版以用户提供的 NEXUS.ORCA TSX 为界面基准。Electron 和浏览器预览共用 [App.tsx](src/App.tsx)。

```text
desktop/
├── main.cjs                Electron 窗口和生命周期
├── build.mjs               React 打包和 Tailwind 样式构建
└── src/
    ├── App.tsx             桌面布局、视图切换、全局命令和快捷键
    ├── features/
    │   ├── projects/       项目导航、快速记录灵感、示例项目进度
    │   ├── topics/         三阶段看板、选中卡片、详情、示例数据和状态更新
    │   ├── session/        会话切换、日志和指令输入
    │   └── channels/       连接器、过滤规则和远程模拟器
    ├── ui/                 内容卡片、趋势图和玻璃高光
    ├── i18n/               语言选择和中英文词条
    ├── useAppearance.ts    组合工作区配色、材质和本地化设置
    ├── useTheme.ts         系统主题和手动切换
    ├── materials.css       导航玻璃、内容表面和明暗主题材质
    └── responsive.css      不同窗口尺寸的布局
```

## 前端设计规范

**字体**：仅 Cala 品牌字标使用手写体。其余界面文字统一使用等宽体，包括标题、正文、导航、按钮、输入框和弹窗。新组件继承全局字体，具体字体栈见 [materials.css](src/materials.css)。 以已确认的 Web 效果为基准：使用原系统等宽字体栈，补充 Menlo 作为 macOS 回退，不强制替换为 Courier。全局视觉采用已确认的 Quiet Tide 概念稿：浅色近白内容底、石墨色文字，深色为中性烟灰；桌面与 Web 共用同一套材质变量。

**材质**：以 [Quiet Tide 已确认概念稿](../docs/design/references/quiet-tide-approved.png) 为视觉基准。全高侧栏与顶部栏共用一体连续的玻璃外壳，交界处不留缝、不独立圆角。柔和波纹只出现在外壳和边缘，阶段标题与内容区域保持干净；不使用点阵、鼠标追光、大面积青色或厚重灰雾。左下角主题和语言控件保持现有设计。

**阶段**：看板固定为「工作中 / 需要你 / 已完成」（Working / Needs You / Done）。原 Radar、Exploring、Executing 卡片归入工作中，保持各自卡片样式；审批、提问、失败或中断归入需要你。

**布局**：主区域始终使用看板；All Projects 汇总当前 Space 的 Topic，项目导航只筛选同一看板，不替换为项目卡片总览。顶部栏展示项目相关操作和监控读数。指标配置入口紧邻右上角的监控读数。语言和主题作为独立图标常驻侧栏底部，可直接切换。侧栏收起时两个控件纵向排列。

## 修改入口

| 要改的操作 | 从这里开始 |
|---|---|
| 切换项目 | [ProjectNavigation](src/features/projects/ProjectNavigation.tsx) 发出选择，App 保存当前项目 |
| 打开卡片 | [TopicBoard](src/features/topics/TopicBoard.tsx) 调用 openTopic，[SessionPage](src/features/session/SessionPage.tsx) 展开选中的 Topic 与 Task 会话 |
| 继续会话 | [SessionPage](src/features/session/SessionPage.tsx) 提交输入；[transcript](src/features/session/transcript.ts) 将事件映射为消息与执行记录 |
| 切换渠道视图 | [useChannels](src/features/channels/useChannels.ts) 保留连接器开关、规则和模拟器输入 |

## 构建与预览

在 desktop 目录运行 `npm run build` 更新[浏览器预览](../docs/design/workspace/preview.html)，或运行 `npm start` 启动 Electron。Tailwind 扫描 src 下的 TS 和 TSX 文件。

桌面通过 IPC 访问真实 Host；Web 预览使用独立本地数据，并在页面工具栏显示「演示模式」。Session 页默认以 280px 宽度从右侧滑入，高度填满顶部 Bar 以下区域，以覆盖方式展示，不挤压看板、不改变卡片尺寸，未遮挡部分仍可操作；点击展开按钮才占满整个内容区，可随时收回；关闭后保留看板滚动位置。Topic 在看板中组织 Task，点击 Task 打开它唯一的逻辑 Session。Session 仅展示当前 Task 标题、状态、对话与输入；不提供任务切换或创建入口。变更预览和审批操作合为一块，执行记录默认折叠。会话使用游标轮询，支持启动、续接、停止和内联审批；Codex 消息增量合并为正文，执行记录默认折叠。输入草稿按 Task 保留。Web 发送仅保存演示消息，不运行 Agent。

Chat 结构参考 [Orca 官方 Chat UI 文档](https://orca.dev/docs/agents/native-chat)，保持 Cala 配色和字体。动画仅在未启用减少动态效果时运行。

展开 Session 后，左侧保留对话，右侧为浏览器 / Markdown 工具区；分隔条支持拖动、方向键调整及双击复位，收回后保留工具状态。桌面浏览器使用 Electron webview，支持前进、后退、刷新、停止及持久化登录状态；新窗口链接在当前浏览器视图打开。Web 预览显示桌面能力提示，不嵌入 iframe。Markdown 可打开本地文件并切换阅读 / 源码。演示任务提供标记为「示例」的文档；尚未自动接入 Agent 产物。
