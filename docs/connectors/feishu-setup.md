# 在 Cala 接入飞书

在运行 cala-core 的同一台机器上安装 Node.js 22.13 或更新版本。每个飞书账号对应一个企业自建应用和一位操作用户。机器人通过飞书官方 Node SDK 发起出站长连接。

## 在 App 扫码连接

在设置的连接页点击「连接飞书」，也可以从桌面菜单「飞书 → 连接飞书」打开。用飞书扫描 Cala 显示的二维码，在手机上确认创建应用和授权。Host 自动保存该应用的身份、配置长连接并核对线上订阅；App 显示「已连接」后，将机器人加入项目群。若租户需要管理员批准，批准后重新点连接，Host 会接着配置已创建的应用。Base 文件本身仍需给机器人编辑权限。

开发运行时在仓库根目录执行 `npm ci --prefix connectors/feishu` 和 `cargo run -p cala-core`，另启 `npm start --prefix desktop`。桌面可通过原有 CALA_URL / CALA_TOKEN 连接远程 Host，扫码凭据只保存在 Host 数据目录（Unix 文件权限 0600）。重启 Host 后会自动启动已配对的连接器。原有显式配置 CALA_FEISHU_WORKER 的部署可沿用。

## 群内使用

将机器人加入项目群，在欢迎卡点「绑定 Project」并选择项目。也可 @机器人 发「绑定」。@机器人 输入目标即可建立 Topic。点击 Topic 卡「运行任务」用默认 Codex 执行该目标；要指定不同任务，请回复该卡「@机器人 运行 具体要求」。回复任务卡可继续原 Session；卡片显示当前状态、结果和停止按钮。审批卡列出可用决定。单个提问用「@机器人 回答 答案」回复该卡，多题用逐题 answers 映射的 JSON。配置的所有者可操作，群成员可阅读已发布的卡片。

## 多维表格和官方 App

在已绑定群内发送「@机器人 接入表格 https://你的租户.feishu.cn/base/…」。Base 汇总所属 Space 的全部项目，表内新建的 Topic 进入该 Space 的 Inspiration。桌面「飞书 → 管理绑定」可以选择 Space 绑定 Base，或选择 Project 绑定群。群 ID 在欢迎卡中。在该菜单也可以分别解除绑定。Core 和桌面默认共用当前用户主目录的 `.cala/`，与启动位置无关。显式设置的 `CALA_TOKEN` 或 `CALA_DATA_DIR` 优先。远程连接通过 `CALA_URL` 和 `CALA_TOKEN` 配置。

Connector 建立 Cala Topics、Cala Tasks 两张关联表及项目看板，回填现有项目数据。看板可在飞书中按「阶段」分组。授权用户新增有标题的 Topic 行或改标题会同步到 Cala。CLI 状态由 Cala 写入。当前入站依赖飞书投递记录事件，未投递的离线编辑尚无全量冲突对账。请保留托管字段与关联记录。表格错误可在 Host 终端看到。解除绑定停止后续同步，已有群消息和表格数据保留。

## 验证

先 `cargo build --locked`，再从仓库根目录运行 `npm test --prefix connectors/feishu`。测试使用真实 Cala Core、测试 CLI 和模拟飞书接口。真实租户需验证进群事件、卡片回传、文件事件和文档权限。[飞书应用 SDK](https://github.com/larksuite/node-sdk)

在设置的连接页扫码后，Cala 自动识别名称和操作者。首次连接复用 Personal 预留的默认账号，后续账号在 Space 设置中选择。多个 Space 可共用同一账号。切换账号后，原账号的绑定暂停同步，切回原账号可继续使用。

启用期间，Core 负责在进程退出后重试，间隔从 1 秒递增到 60 秒。手动断开后保持停用。点击「交给 Agent」会在当前 Space 的灵感项目中启动 Topic，授权仍在连接页完成。
