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
    │   ├── topics/         五列看板、选中卡片、详情、示例数据和状态更新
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

**字体**：仅 Cala 品牌字标使用手写体。其余界面文字统一使用等宽体，包括标题、正文、导航、按钮、输入框和弹窗。新组件继承全局字体，具体字体栈见 [materials.css](src/materials.css)。

**布局**：顶部栏展示项目相关操作和监控读数。指标配置入口紧邻右上角的监控读数。语言和主题作为独立图标常驻侧栏底部，可直接切换。侧栏收起时两个控件纵向排列。

## 修改入口

| 要改的操作 | 从这里开始 |
|---|---|
| 切换项目 | [ProjectNavigation](src/features/projects/ProjectNavigation.tsx) 发出选择，App 保存当前项目 |
| 打开卡片 | [TopicBoard](src/features/topics/TopicBoard.tsx) 调用 openTopic，[TopicDetails](src/features/topics/TopicDetails.tsx) 展示同一份选中数据 |
| 继续会话 | [SessionComposer](src/features/session/SessionComposer.tsx) 提交输入，[useTopics](src/features/topics/useTopics.ts) 更新当前原型卡片的会话记录 |
| 切换渠道视图 | [useChannels](src/features/channels/useChannels.ts) 保留连接器开关、规则和模拟器输入 |

## 构建与预览

在 desktop 目录运行 `npm run build` 更新[浏览器预览](../docs/design/workspace/preview.html)，或运行 `npm start` 启动 Electron。Tailwind 扫描 src 下的 TS 和 TSX 文件。

当前交互使用本地示例数据，保留基准稿里的卡片和会话标签。接入真实 Host 时，在 src/api/ 封装请求、快照读取和事件游标轮询，并按「一个 Task 对应一个逻辑 Session」映射数据。协议见[共享 API](../docs/api.md)。
