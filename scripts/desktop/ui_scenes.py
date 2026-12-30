"""Fixed regions in logical pixels. Default viewport 1440 × 868. No per-image translation.

Use the same box for both renderers. Popups include the anchor and margin,
not just the text. Every paired screen is inventoried by ui-report.py.
"""
FULL = (0, 0, 1440, 868)
MAIN = (259, 60, 1432, 860)
CHAT = (970, 60, 1432, 860)
FORM = (443, 100, 998, 776)
NAV = (0, 0, 260, 868)
TOOLS = (260, 60, 1432, 860)
SETTINGS = (278, 72, 1415, 855)
DETAIL = (505, 76, 1406, 855)
TOP = (267, 5, 886, 643)
LEFT = (257, 59, 973, 860)
CENTER = (411, 80, 1050, 802)
SCENES = {}
WINDOWS = {}



def register(group, region, lines):
    for line in lines.strip().splitlines():
        key, title = line.strip().split(maxsplit=1)
        assert key not in SCENES, key
        SCENES[key] = (group, title, region)


register("网络与会话", CHAT, """
picker-failed 拉取安装列表失败
picker-access 权限中断重试
picker-models-failed 模型列表中断
picker-recovered 重新选择模型
picker-miss 筛选无匹配模型
link-answer 会话中的文档链接
visual 内嵌交互图
visual-find 查找含交互图的消息
visual-after 滚过长回复
visual-back 搜索返回交互图
""")
register("文件与工具", TOOLS, """
link-guide 打开带相对链接的文档
link-code 跨文件选中源码行
""")
register("中文输入", CHAT, """
ime-marked 表情后标记中文
ime-chinese 中文提交
ime-sent 自定义发信键与多行输入
""")
register("中文输入", (453,711,1238,857), """
ime-spelling 输入拼音
ime-converted 选词预编辑
ime-rounds 循环转换与撤销
""")
register("中文输入", TOOLS, """
ime-receipt 多行输入发送与回执
""")
register("工作台", FULL, """
global-tools 全局工作区终端
global-add 工作区开新标签
global-two 工作区第二个标签
global-back 关闭全局工作区
local-created 本地项目创建成功
cloned 克隆后切到新项目
board-light 浅色看板
board-dark 深色看板
again 关闭并重新打开桌面窗口
project 项目看板
board-progress 进行中的任务
board-progress-dark 进行中的任务 · 深色
empty-light 空工作区
empty-dark 空工作区 · 深色
connection-failed 连接失败
connection-detail 连接错误详情
connection-retrying 重新连接
connection-restored 恢复连接
connection-stale 保留上次工作区
connection-current 重新连接后保留草稿
""")
register("工作台", (1250, 50, 1436, 128), """
ax-create Tab 聚焦新建话题
ax-return 关闭新建话题后的焦点
""")
register("新建与分支", (443, 115, 998, 762), "ax-racing 用键盘或辅助功能打开竞赛")
register("工作台", (1045, 180, 1425, 375), "ax-task 关闭会话后的焦点")
register("工作台", (911, 49, 1340, 566), """
notifications 动态通知
notices 待处理动态
notice-again 通知刷新
notice-unread 未读分组
notice-read 分组标记已读
alerts 提醒列表
""")
register("工作台", (727, 57, 1427, 612), """
meters 监控指标
meters-all 全部指标
meters-bar 顶部指标
meters-work 工作指标
board-menu 看板菜单
""")
register("会话", (1193, 158, 1422, 242), """
bubble-13 首句气泡 · 13 px
bubble-14 首句气泡 · 14 px
bubble-15 首句气泡 · 15 px
bubble-16 首句气泡 · 16 px
bubble-17 首句气泡 · 17 px
bubble-18 首句气泡 · 18 px
bubble-20 首句气泡 · 20 px
bubble-dark 首句气泡 · 深色
bubble-cancel 关闭搜索回到首句
bubble-select 选中首句
""")
register("会话", (981, 160, 1422, 286), "bubble-hit 搜索命中首句")
register("会话", (985, 332, 1422, 625), "bubble-wrap 手动与自动换行")
register("会话", CHAT, """
session 首条消息
running 执行中
steered 立即补充的回执
long 120 轮对话
request 等待回答
request-text 填写回答
request-result 答复完成
request-expired 等待回答时中断
request-return 返回待回答会话
approval-decline 键盘选择拒绝
go-quick 快速创建的会话
go-match 搜索命中后跳到正文
go-refind 会话内重新查找
go-repeat-last 同一消息的最后一处
go-repeat-mid 跳至中间一处
go-repeat-first 跳至第一处
go-repeat-wrap 从最后一处回到开头
go-repeat-back 反向查找
notice-git 代码提醒
notice-pending 通知中的待处理请求
approval 请求审批
approval-details 审批详情
approval-result 审批结果
session-config 会话配置入口
context-meter 上下文用量
context-sample 上下文详情
context-filter 筛选上下文
context-skills 已加载技能
context-detail 消息占用明细
context-chinese 中文搜索
context-no-match 上下文无匹配
context-pending 压缩中
context-finished 压缩完成
context-failed 压缩失败后可重试
config-ask 审批策略
config-auto 自动审批
config-accounts 账户选择
config-applied 切换模型与推理强度
config-small 收起后的权限与模型
failure-session 模型不可用
failure-menu 更换不可用的模型
failure-ready 重试前的模型
failure-retried 原会话重试后
tier-reset 切换模型后还原速度
tier-extended-select 多档服务速度
tier-drop 多档速度菜单
tier-flex 弹性服务速度
tier-extended-reset 多档速度回到默认
tier-standard 标准速度
tier-select 服务速度
tier-fast 快速模式
tier-ultra 最高推理强度
tier-miss 模型无匹配
""")
register("会话", (967, 513, 1430, 856), """
stream-paused 流式回复第 36 段暂停
stream-resumed 收齐 72 段与最终回复
queue-1 排队一条消息
queue-2 两条待发消息
queue-restore 取回并保留草稿
queue-long 长文本待发
queue-full 较多消息时滚动
""")
register("会话", (967, 729, 1430, 856), """
prediction-blank 空白输入建议
prediction-prefix 中文补全建议
prediction-filled 点击采纳建议
""")
register("会话", (800, 60, 1432, 860), """
config-effort 推理强度
tier-effort 推理级别
tier-extended-effort 多档速度推理级别
""")
register("会话", MAIN, """
failure-board 失败任务的看板卡片
expanded 展开会话
find 会话内搜索
context 上下文窗口
chat-agent 模型菜单
config-wide 展开后的配置入口
config-popup 展开后的模型菜单
""")
register("消息与代码", CHAT, """
return-value 中文与返回值
selection-span 跨表格与代码复制
selection-paragraphs 跨段落与列表复制
process 执行小结
activity 执行过程
log-closed 长日志收起
log-first 长日志开头
log-next 日志滚动
log-folded 折叠日志
activity-step 工具调用
activity-diff 代码变更
activity-patch 补丁内容
activity-scroll 补丁滚动
story-plan 执行计划
story-plan-open 读取文件组
story-plan-read 文件明细
plan-timeline 任务步骤
plan-details 步骤明细
browser-status 浏览状态
browser-result 浏览结果
hover-base 消息内链接
hover-actions 链接操作
hover-path 文件路径
hover-open 内嵌浏览器
path-preview 路径链接
gen-failed 生成图片失败
gen-retried 重新生成图片
photos-ready 附件待发送
photos-sent 附件已发送
doc-attached 会话里的文档附件
upload-error 附件失效后保留输入
page-retry 加载后续消息失败
page-recovered 原地重试后续消息
long-target 120 轮会话查找开头
long-restored 重开恢复搜索位置
long-code 连续正文中的代码块
long-later 重开会话后继续下滚
long-checkpoint 继续下滚后定位订单 018
long-reduced 减少动效下翻页滚动
photo-strip 大图消息
chart 内嵌图表
chart-open 展开图表
chart-dark 深色图表
chart-scroll 图表滚动
chart-search 搜索浮层下保留展开图表
viz-file 文件图表
mermaid 流程图
html-links 文档入口
""")
register("消息与代码", MAIN, """
return-wide 展开代码块
activity-full 展开执行记录
activity-tab 变更标签页
activity-fold 折叠文件差异
activity-unfold 重新展开差异
chart-back 从内嵌图表返回看板
photo-middle 大图消息中段
photo-tail 大图消息末尾
photo-expanded 展开大图消息
""")
register("消息与代码", FULL, """
mermaid-modal 流程图预览
mermaid-in 放大流程图
photo-light 大图预览
photo-zoom 图片附件
photo-large 图片附件放大 125%
photo-zoomed 原图放大两倍
gen-zoom 生成结果预览
viz-wide 跨栏图表
viz-wide-open 展开跨栏图表
""")
register("新建与分支", (443, 177, 998, 694), """
topic 新建话题
""")
register("新建与分支", FORM, """
topic-attachments 新建话题附件
topic-files-cancelled 放弃多附件草稿后重开
topic-tray 多附件横向滚动
topic-tray-next 移除后焦点
topic-project 项目选择
topic-selected 选定项目
topic-draft-end 长草稿末尾
topic-draft-start 长草稿回到开头
topic-team 协作模式
topic-branch 切换分支
topic-agent 配置 Agent
topic-race 独立竞赛
topic-race3 添加参赛者
topic-task 新建会话
topic-forks 分叉来源
topic-forked 选择来源
topic-fork-race 分叉竞赛
topic-pairs 两路分叉要求
topic-ready 选好分支、模型与附件
topic-uploading 正在上传附件
topic-creating 上传后创建话题
topic-failed 丢失创建回执
""")
register("新建与分支", (443, 54, 998, 814), """
topic-race-team 协作竞赛
topic-twenty 二十支参赛团队
topic-restore 取消二十组竞赛后重开
topic-focus-after-removal 移除后从下一项继续编辑
""")
register("新建与分支", (275, 155, 1041, 795), """
topic-fork-result 分叉竞赛已创建
""")
register("新建与分支", (1041, 137, 1416, 748), """
fork-board 分叉任务卡
fork-group 分叉任务组
cutoff-group 长会话分叉任务组
""")
register("新建与分支", CHAT, """
topic-created 重试后进入会话
fork 分叉会话
fork-history 展开父会话
fork-parent 返回父会话
fork-old 打开分叉前的记录
fork-paged 分叉记录翻到开头
children 子任务
team-session 指挥会话
team-open 协作切换
team-worker 执行会话
team-commander 返回指挥
team-list 协作成员
""")
register("新建与分支", MAIN, """
children-board 子任务看板
children-wide 展开子任务
children-pane 并排会话
children-other 切换子会话
children-typed 两侧独立草稿
children-back 换回第一条子会话
children-sent 只向子会话发送
children-resized 调整分栏
children-closed 收起子会话
team-wide 展开协作会话
race-compare 竞赛对照
race-running 进行中的选项
race-chat 单个参赛会话
race-tabs-end 显示末项标签
race-tabs-start 键盘切回首项
race-tabs-second 列表切换到第二项
race-many 20 组竞赛
race-hover-last 悬停最后一项
race-reduced-open 减少动效时展开
race-reduced-closed 减少动效时收起
race-focus-second 键盘聚焦第二项
race-needs 键盘筛选待处理
race-done 键盘筛选已完成
race-roster 展开 20 组选项
race-tick1 滚轮向下 1 格
race-return 反向滚回开头
race-tick32 滚轮向下 32 格
race-last 滚动到最后一组
race-winner 采用后的会话入口
race-history 已采用竞赛的历史
race-twenty 第 20 项对比
race-direct 直达第 20 项
race-drafts 左右各写一份草稿
race-sent 右侧发送后保留左侧草稿
race-adopted 从看板打开已采用的方案
race-filter 筛选模型组合
""")
register("新建与分支", (653, 141, 1041, 830), """
race-open 展开竞赛
race-stop-one 停止第一个执行中的方案
race-stop-two 停止第二个执行中的方案
""")
# The card moves into the first column when the last active worker stops.
register("新建与分支", (265, 141, 653, 830), """
race-reversed 反向收起
race-reopened 连续操作后展开
race-chained 竞赛列表滚到底后滚动外层
race-adopting 等待采用完成
""")
register("新建与分支", (480, 134, 960, 734), """
race-sheet 全部方案
race-sheet-query 筛选参赛组合
""")
register("网络与会话", (969, 61, 1432, 268), """
title-clipped 侧栏中的长会话标题
title-tip 悬停显示完整标题
""")
register("网络与会话", (259, 60, 1432, 225), """
title-full 展开会话后查看标题
""")
register("话题管理", (590, 126, 643, 168), """
count-rise 拖入待处理 · 数量上升
count-reduced 减少动态效果 · 拖回已完成
""")
register("话题管理", (270,170,647,352), """
heading-mark 选中话题标题
heading-fold 收起话题
heading-long 过长的话题标题
heading-partial 复制长标题中的一段
""")
register("话题管理", MAIN, """
card-context 话题右键菜单
card-menu 话题操作
card-done-menu 完成话题菜单
card-undo 撤销移除
card-undo-last 单独恢复相邻的已归档话题
board-behind 会话后方的看板
board-updated 会话内收到看板标题变更
board-restored 会话内收到看板标题恢复
git-drag-start 拖动已完成任务前
git-drag 移动到待处理
git-back 拖回已完成
source-board 来源摘要
source-popover 来源浮层
source-one 单个来源
source-two 多个来源
git-empty 暂无修改
git-whole 全部修改
git-blocked 暂不可用的操作
git-team 协作修改
git-context Git 菜单
git-change 变更文件
git-clean 已清理的工作树
git-file 代码文件
git-task 会话修改
git-patch 折叠差异片段
directory-board 多会话看板
directory-scroll 多会话卡内滚动
directory-working 运行中的会话
directory-result 打开选中的会话
archive 归档列表
archive-project 按项目筛选
archive-keyboard 键盘恢复条目
archive-last 归档末项
archive-next 还原末项后焦点
interrupted-board 中断后返回看板
archive-hit 归档搜索
archive-restored 还原归档
archive-empty 归档为空
""")
register("话题管理", CENTER, """
card-rename 重命名话题
card-sources 消息来源
source-form 编辑来源
source-page 首批 20 个关联来源
source-more 滚动加载剩余来源
directory 会话目录
directory-next 下一条会话
directory-match 筛选会话
directory-empty 无匹配会话
""")
register("话题管理", CHAT, """
source-session 来源会话
source-removed 会话内移除一个来源
directory-started 启动列表末尾的会话
""")
register("搜索与导航", TOP, """
search 搜索工作区
go 快速打开
go-actions 命令
go-empty 搜索为空
go-exact 精确匹配
go-next 切换搜索结果
go-last 跳到第 90 个话题
go-message 连续输入后定位消息
go-project 项目范围
go-recent 最近使用
go-scope 切换范围
go-scoped 当前范围
go-text 消息匹配
""")
register("搜索与导航", MAIN, """
search-exact 文件搜索 · 200 条结果
search-limited 文件搜索 · 超过上限
search-tail 搜索结果末尾
search-name 按文件名搜索
search-only 定位最后一行
search-middle 定位中间行
""")
register("搜索与导航", NAV, """
rail 侧栏
rail-spaces 切换空间
group-empty 空分组
group-collapsed 折叠分组
group-undo 撤销移动
group-keyboard 回车创建分组
grouped-spaces 有分组时切换空间
""")
register("搜索与导航", (0, 0, 617, 863), """
spaces 空间列表
remote-spaces 打开菜单时收到新空间
rail-peek 侧栏预览
peek 项目预览
peek-more 更多项目
move-project 移动项目
group-moved 项目分组
group-dragged 拖动项目进分组
move-group 选择分组
""")
register("搜索与导航", CENTER, """
new-group 新建分组
new-space 新建空间
new-project 新建项目
clone 从 URL 克隆
clone-ready 填写克隆地址
new-project-local 选择本地目录
cloning 克隆中按 Esc
clone-exists 同名目录已存在
clone-invalid 非法仓库地址
""")
register("文件与工具", (704, 110, 1186, 846), """
term-workspace 会话内终端
term-probe 终端图像协议查询
term-kitty 分片传入 Kitty 图片
term-delete 删除 Kitty 图层
term-sixel SIXEL 色块
term-iip iTerm 图片与动图
term-scroll-images 终端上滚 20 次后
term-old-images 终端继续上滚 32 次后
term-local 终端读取工作区图片
term-thumbnail 压缩到一个单元格
term-restored 重新显示原分辨率细节
term-reset 重置终端后清理图层
term-ime 终端拼音输入
term-ime-wide 表情与汉字组合
term-text 终端提交中文
term-color 带颜色的中文输出
term-split 左右分栏
term-three 三个终端
term-zoom 放大当前分栏
term-two 关闭放大分栏
term-one 回到单栏
term-branches Git 子命令与分支
term-directory 中文目录补全
term-completion-dir 切换目录后补全
term-reference 带行列的路径链接
term-reference-open 跳转到文件行列
term-reference-missing 文件不存在
term-reference-error 无法访问的绝对路径
term-reference-resume 恢复键入
term-reference-retry 再打开有效路径
term-branch-options 自建分支补全
term-narrow 窄分栏下选第 32 项
term-prediction 命令历史预测
term-accepted 接受预测后执行
term-ratio-drag 拖动终端分隔线
term-half 双击恢复均分
term-keyboard 键盘调整分栏
term-deep 第三个终端
term-deep-first 回到第一栏
term-deep-mid 聚焦中间终端
term-neighbor 关闭后选中相邻终端
term-tail 输出 240 行
term-top 拖到历史顶部
term-return 拖回历史底部
term-wheel-one 终端上滚一格
term-wheel-many 终端上滚十八格
term-wheel-back 终端反向滚回原处
term-long 中英文终端输出
term-wrapped 分栏后历史行自动换行
term-selected 跨软换行选中中英文
term-restored-width 恢复宽度后重排历史行
""")
register("文件与工具", TOOLS, """
closed-term 关闭最后一个终端
workspace 工具区
new-tool 新建标签页
browser 浏览器
browser-invalid 无效地址
preview 会话内网页
preview-back 浏览器后退
preview-forward 浏览器前进
preview-reload 浏览器刷新
side-result 侧边聊天回复
side-follow 多轮追问与行内代码
side-hold 等待回答时继续编辑
side-stopped 中止后保留问题与草稿
side-failed 侧聊失败与重试输入
side-restored 重开侧聊后恢复历史和草稿
side-rejoined 重开会话后继续等待侧聊
conflict 文件写入冲突
discard 放弃修改确认
restored-conflict 关闭后恢复冲突草稿
side 辅助会话
task-terminal 会话终端
term-completion 终端补全
term-options 终端选项
term-filename 文件名补全
term-file-menu 文件候选项
term-next 下一条补全
term-fresh 新终端
document 文件阅读
layout-default 文件工作区初始比例
layout-chat-end 主会话分隔线最大值
layout-tree-home 文件树最窄宽度
layout-changes-end 文件树最大高度
layout-changes-home 改动列表最大高度
layout-reset 双击恢复分栏布局
editing 文件编辑
file-diff 文件修改
diff 变更列表
file-cards 文件清单
snapshot-file 历史文件
doc-flow 文档流程图与嵌套排版
doc-flow-zoom 从文档放大流程图
doc-flow-wide 宽屏流程图
doc-flow-error 流程图语法错误
doc-picture 相对路径图片
doc-picture-open 从文档打开图片
doc-picture-last 引用图片和失效路径
notes-metadata 文档元数据
notes-wide 宽屏文档
notes-wide-source 宽屏源码
image-file 文件图片
image-small 文件图片缩小
image-150 文件图片放大
image-panned 移动放大后的图片
current-file 当前文件
path-line 跳转代码行
path-space 含空格的路径
html-view HTML 预览
html-source HTML 源码
html-image 文档内图片
html-note 文档内备注
html-updated 文件刷新
html-strip 文档标签滚动
html-refresh 再次打开网页
html-actions 网页预览上方的工具菜单
pdf PDF 阅读
pdf-page2 PDF 第二页
pdf-menu PDF 上方的工具菜单
raw 下载二进制文件后保留 PDF
conflict-snapshot 保留历史快照修改
lookup-chat-find 文件切换为消息搜索
review-source 源码批注
review-source-menu 源码选区菜单
review-source-note 已保存源码批注
review-shifted 插入空行后的位置
review-shifted-list 编辑后的批注列表
review-shifted-draft 插入批注后的草稿
lookup-first 查找首处
lookup-middle 查找跳转至第 50 笔
lookup-last 查找末处
lookup-original 原文预览
lookup-source 查看源码
lookup-find 文件内搜索
review 文档批注
review-list 批注列表
review-composer 批注输入
review-selection 选中原文
review-menu 选择菜单
review-edit 编辑批注
review-saved 已保存批注
review-done 完成审阅
review-undo 撤销批注
syntax-read Rust 源码
syntax-edit Rust 切到编辑
syntax-change Rust 修改与重新着色
syntax-return Rust 撤销后回到源码
reader-crlf 中文、制表符与 CRLF
reader-word 选中两个汉字
reader-keys 键盘扩展至换行
reader-wrap 跨行选择
reader-all 选中整个文件
reader-end 文件末尾
reader-edit 全选后进入编辑
reader-back 返回只读源码
reader-home 文件首行
reader-last 源码定位第 398 处
reader-first 源码循环到首处
reader-edit-top 编辑时首处
reader-edit-last 编辑时末处
reader-find-back 带着查询回到源码
reader-new-query 缩短查找词
reader-edit-query 进入编辑后重新查找
patch-first 选中差异中的汉字
patch-note 批注变更行
patch-lines 跨差异行选择
patch-edge 拖至底部滚动
patch-all 选中完整差异
patch-end 差异底部
patch-last 已复核的最后一处
hunks 代码差异
hunks-find 搜索修改
hunks-folded 折叠文件
hunks-next 下一处修改
hunks-last 最后一处修改
hunks-scoped 文件全部改动
hunks-edit 编辑后重新计算差异
hunks-uncommitted 文件未提交的改动
""")
register("Cala Bot", (1054, 60, 1432, 860), """
bot-plan-edit 编辑计划
bot-plan-daily 改为每天执行
bot-plan-saved 保存新名称和频率
bot-plan-run 手动运行计划
bot-run-file 打开运行结果
bot-versions 文件版本列表
bot-old-version 选择旧版本
bot-zone-chosen 切换至纽约时间
bot-plan-confirm 删除确认
bot-plans-empty 删除后的计划列表
bot-memory-edit 编辑记忆
bot-memory-saved 保存记忆
bot-memory-erase 忘记前确认
bot-memory-empty 清空后
bot-delivery-open 查看文件版本
""")
register("Cala Bot", MAIN, """
bot-delivery 交付文件
bot-latest-version 更新交付文件
bot-quoted-version 引用旧版本
bot-delivery-reply 追问指定文件版本
""")
register("Cala Bot", MAIN, """
bot 首页
bot-chat 会话
bot-week Markdown 周报
bot-release-list 清单、原始标签和链接
bot-literal 纯文字指令
bot-dark 应用深色主题
bot-light 恢复浅色主题
bot-agent-change 更改管家
bot-landing 空记录首屏
bot-reply 首次响应
bot-stream 流式输出
bot-stop-result 停止指令回执
bot-read 打开有未读消息的会话
bot-read-all 向上滚动后
bot-radar 连续切换主题并打开雷达
bot-up 向上回看交付文件
bot-near 接近历史起点
bot-loaded 等待补页完成
bot-next-tick 补页完成后再滚一格
bot-reverse-tick 反向滚回补页位置
bot-older 触发历史加载
bot-archive 加载较早的 8 条历史
bot-summary-flash 从任务摘要定位消息
bot-stop 进行中的任务
bot-stop-expanded 停止操作入口
bot-stopped 停止任务后
bot-question 选择回归环境
bot-answered 回复问题
bot-docked 回答后切到侧栏
bot-docked-pulse 侧栏动态中的任务
bot-opened 保持侧栏打开会话
bot-session-tools 在会话内展开工具
bot-session-back 关闭工具后恢复聊天
bot-collapsed 收起会话后回到项目
bot-paging-start 66 份交付文件
bot-oldest 查看最早的交付文件
bot-reveal 从对话打开会话
bot-moved 更换项目后保留当前页面
bot-created 创建项目后查看 Radar
bot-stream-finished 流式结束
bot-summary-pulse 大量交付文件预览
bot-summary 进行中的任务摘要
bot-summary-open 跳至更早的任务
bot-summary-return 返回原来的阅读位置
bot-summary-many 多任务摘要
bot-summary-jobs 从摘要查看任务
bot-file 文件
bot-files 文件列表
bot-history 历史
remote-mesh 经第三台设备读取历史
bot-jobs 工作列表
bot-recent 跟进与最近决策
bot-recent-search 筛选当前工作
bot-follow 跟进详情
bot-unfollow 停止跟进后
bot-jobs-back 返回列表
bot-memory 记忆
bot-models 模型
bot-plan-detail 计划详情
bot-plan-new 新建计划
bot-plans 计划
bot-preferences 偏好
bot-pulse 动态
bot-quote 引用消息
bot-search 搜索
bot-search-hit 搜索命中
bot-settings 设置
bot-side 侧栏
bot-side-pulse 侧栏动态
bot-side-wrap 侧栏停留 10 秒后
bot-work 任务详情
""")
register("统计与资源", MAIN, """
statistics 统计
stat-data 使用记录
stat-data-bar 使用量分布
stat-data-day 单日使用记录
stat-day-earlier 热力图键盘后退一周
stat-selection 自定义日期选择
stat-custom 两天的自定义用量
stat-data-detail 记录详情
stat-data-model 模型记录
stat-detail 明细
stat-filter 筛选
stat-model 模型分布
stat-projects 项目分布
stat-range 日期范围
stat-selected 选定日期
stat-seven 近七日
stat-week 周视图
quota-subscriptions 订阅列表
""")
register("统计与资源", (0, 195, 443, 844), """
resources 资源监视器
resource-memory 内存
resource-menu 进程菜单
resource-process 进程详情
resource-types 进程类型
resource-run 终端中的运行进程
resource-prompt 停止前确认
resource-stopped 确认后刷新进程列表
""")
register("统计与资源", (0, 282, 721, 868), """
stat-data-brief 用量摘要
stat-brief 统计摘要
quota 配额
quota-refresh 刷新配额
""")
register("首次配置", (1020, 342, 1424, 552), """
install-hover 查看安装命令
install-pinned 固定安装说明
""")
register("首次配置", (1020, 116, 1424, 272), """
install-cli 悬停后移入命令
install-copy 跨行选择安装命令
""")
register("首次配置", (925, 610, 1422, 863), """
install-batch 同时查看两条安装命令
""")
register("首次配置", (519, 65, 1045, 272), """
install-purpose 连接器用途
""")
register("首次配置", FULL, """
setup-light 环境检查 · 浅色
setup-components 安装组件与版本
setup-dark 环境检查 · 深色
setup-tools 工具
setup-connectors 连接
setup-accounts 账号
setup-permissions 权限
setup-add 原地添加账号
setup-back 返回账号步骤
setup-finish 进入空工作区
""")
register("常规设置", SETTINGS, """
settings 通用
general 常规选项
general-dark 设置页切换深色
general-english 修改外观并切换英语
general-restored 重新打开保留外观与语言
voice 语音输入
settings-2 快捷键
settings-3 连接
settings-4 设备
settings-5 Agent
settings-6 空间
settings-7 项目
""")
register("语言切换", SETTINGS, """
language-zh-TW 繁体中文
language-en 英语
language-fr 法语
language-es 西班牙语
language-ko 韩语
language-ja 日语
language-zh-CN 回到简体中文
""")
register("常规设置", DETAIL, """
menu-dock Dock 图标
menu-locale 界面语言
menu-mode 消息投递
menu-palette 终端配色
menu-size 聊天字号
shortcuts 快捷键清单
shortcut-key 按键查找
shortcut-mouse 按修饰键和鼠标查找
shortcut-name 按中文名称查找
shortcut-filtered 筛选后修改快捷键
shortcut-menu 更换按键
shortcut-options 可用按键
shortcut-bottom 清单底部
""")
register("账号与设备", DETAIL, """
account-list 已接入账号
account-up 上移订阅账号
account-remove 移除确认
account-removed 删除后列表
agent-adv 高级设置
agent-variable-hidden 环境变量掩码
agent-variable-shown 显示新填的变量
agent-saved 保存后的变量
agent-removed 删除变量后焦点
agent-components 已安装组件详情
agent-new 本地 Agent 注册
agent-registration 填写名称与命令
agent-registered 已注册的本地 Agent
agent-unavailable 本地命令已移走
agent-unavailable-remove 确认移除不可用的 Agent
agent-unregistered 移除完成，搜索词保留
agent-extra 展开自定义 Agent
agent-sel 默认模型与推理强度
agent-switch 账号自动切换
pair-ready-mesh 双向连接
device-mesh-info 互访与单向访问说明
pair-ready-direct 单向连接
revoke-incoming 撤销对方访问
revoke-outgoing-mesh 撤销互访后解除配对
revoke-outgoing-direct 单向解除配对
api-saved API 服务列表
api-removed 移除后的服务列表
api-confirm 行内确认移除服务
agent-available 可用模型
agent-explicit 自定义模型来源
agent-tier 默认模型与速度
agent-access 默认模型与权限
agent-local 本地 Agent
agent-manual 手动指定
agent-model 模型
agent-route 模型来源
agent-sources 数据来源
agents Agent 列表
api-area 服务商
host-select 选择主机
host-picker 已配对的执行设备
host-remote 另一台设备的 Agent
host-edit 编辑远端启动参数
host-change 切回前保留未保存的编辑
host-saved 远端参数已保存
host-local 核对本机启动参数
remote-pending 远端操作回执待确认
connectors 连接器
connector-installed 已安装的本机连接器
connector-brands 飞书与 Lark 菜单
connector-confirm 卸载 Slack
connector-removed 卸载以后的连接器
devices 当前设备
device-advanced 设备详情
device-bottom 设备工具
device-disks 磁盘
device-changed-disks 设置自动清理后查看用量
disk-search 搜索工作树
disk-archived 归档后的撤销入口
device-changed-advanced 更改根目录后展开高级设置
device-offline 检测到设备离线
""")
register("账号与设备", FORM, """
account-add 添加账号
account-reenter 删除后按回车
account-alias 修改别名
api-custom 自定义服务
api-edit 修改服务商
api-protocol 选择 API 协议
agent-warning 移除本地 Agent
connector-fields 添加 Slack 机器人
api-form 接入表单
api-list 服务列表
device-lines 连接线路
device-pair 配对入口
pair-offer-direct 单向访问确认
pair-offer-mesh 互访确认
pair-ssh 选择 SSH 主机
device-invalid 无效地址
pair-correction 纠正单个数字
pair-link 配对链接
route-relay 中转模式
""")
register("项目与扩展", DETAIL, """
project-settings 项目清单
project-agent 项目 Agent
project-commander 启用项目指挥
project-picker 选择项目模型
project-pick-lead 模型推理强度
project-confirm-lead 保存项目模型
project-off 停用项目指挥
project-channels 消息渠道
project-saved 恢复项目
project-saved-agent 恢复项目模型
space-picked 已选择图标
space-edited 重命名空间
emoji-deep 表情深滚
emoji-bottom 表情末项
emoji-last-picked 选择第 2430 个表情并核对空间图标
space-reopen 恢复空间设置
extension-filtered 扩展空结果
extension-shift 调整扩展区域
extension-disabled 停用项目扩展
custom-saved 恢复自定义配置
extension-reset 恢复全局默认
extension-invalid 无效扩展仓库
extension-installed 安装后默认停用
project-detail 基本信息
project-messages 消息
project-radar 雷达
space-settings 空间设置
space-emoji 空间图标
space-whale 修改空间图标
extension-add 添加卡片扩展
extension-bottom 扩展列表
extension-edit 编辑扩展
extension-filters 过滤条件
extension-global 全局扩展
extension-sort 调整顺序
radar-one 来源详情
""")
register("项目与扩展", FORM, """
extension-zip ZIP 包预览
extension-inspect 本地扩展预览
radar-add 添加来源
radar-config 配置来源
radar-feishu 飞书
radar-imap 邮箱
radar-push 推送
radar-typed 填写反馈来源
radar-source-off 已停用的来源
""")
register("项目与扩展", MAIN, """
radar-list 反馈列表
radar-sources 来源清单
radar-board 待处理消息
radar-detail 消息详情
radar-sources-one 自动启动和暂停后返回来源
radar-evidence-search 搜索反馈证据
radar-archived 归档后撤销入口
radar-restored 恢复待处理项
radar-launched 从反馈生成 Topic
radar-many 44 个问题
radar-more-reports 继续加载反馈
radar-more-issues 继续加载问题
radar-one-result 搜索问题
""")

# A resized desktop still uses desktop navigation. Compare the whole visible window.
for key, title, width, height in (
    ("settings-short","设置导航与首屏",1050,402),
    ("settings-short-tail","滚到底部的设置导航",1050,402),
    ("settings-short-projects","短窗口切换至项目",1050,402),
    ("language-short","短窗口下的语言选择",1050,488),
    ("language-current","短窗口定位已选语言",1050,488),
    ("language-end","跳至最后一种语言",1050,488),
    ("language-first","从尾项回到首项",1050,488),
    ("language-fr-narrow","法语设置与长标签",1030,810),
    ("api-narrow","API 名称与用量",1030,810),
    ("api-tight","API 用量换行",900,810),
    ("api-tight-remove","窄窗口移除服务",900,810),
    ("agent-unavailable-narrow","窄窗移除不可用的 Agent",1030,810),
    ("agent-variable-narrow","启动参数与环境变量",1030,810),
    ("account-list-narrow","展开订阅账号",1030,810),
    ("account-narrow","移除后保留两项账号",1030,810),
    ("topic-draft-narrow","长草稿与光标",392,550),
    ("topic-tray-narrow","缩窄窗口后保留附件位置",320,650),
    ("topic-tray-narrow-end","横向滚到最后一份附件",320,650),
):
    WINDOWS[key]=(width,height)
    register("窄窗口", (0,0,width,height), f"{key} {title} · {width} × {height}")

register("项目与扩展", MAIN, """
board-extensions 扩展更改后的看板
""")
register("搜索与导航", FORM, """
grouped-new-space 创建空间
""")
register("搜索与导航", FULL, """
space-created 新空间
space-return 返回原空间
""")
