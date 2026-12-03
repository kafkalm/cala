# Voice settings v2 — 待确认

替代输入框浮层安装方案。使用 imagegen 生成设置页概念稿；本轮不修改产品代码。

- 固定入口：Settings → Voice input。Session 麦克风缺少本地资源时直接定位此页，记住原 Session 与输入草稿；提供返回入口。
- 模型：当前仅 Whisper Base，显示 Local / Multilingual。下载大小从实际资源清单汇总，查询期间禁用安装；失败可重试查询。用户点击 Install 才下载。
- 状态：未安装 → 下载中（整体进度、取消）→ 已安装。下载失败显示简短错误和 Retry；资源丢失重新引导。
- 安装成功停留本页，提供 Back to Session，不自动录音。直接由设置进入时不展示 Session 返回按钮。
- 麦克风：设备选择、主动 Test、Stop、试听及实际转写结果。权限在用户主动测试或录音时申请；拒绝时给出可操作入口。模型未安装可选择设备，但转写测试不可用。
- 页面选项即时生效，不新增 Save。测试开始不发送消息，返回 Session 保留草稿。
- 本机设置，独立于 Topic 执行设备。Web 与桌面共享页面；Apple Speech 尚未实现，不展示可用选项。

概念图中的 From manifest 为设计占位，实际 UI 必须替换为真实下载大小；不能发布这段占位文案。
