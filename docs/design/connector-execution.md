# 从项目群到执行设备

```mermaid
flowchart TD
    H["选一台常在线的 Core 托管 Connector"] --> F["飞书扫码连接，邀请机器人进群"]
    H --> S["Slack 安装应用，启用 Socket Mode，邀请机器人进频道"]
    H --> P["配对其他执行设备，各自准备本地 Project"]
    F --> B["所有者绑定群或频道到托管机的 Project"]
    S --> B
    B --> D["@机器人发送目标，生成草稿卡"]
    D --> M{"使用哪台设备？"}
    M -->|"本机或群默认设备"| V["确认目标设备与执行模式"]
    M -->|"换设备"| R["选择已配对的 Core"]
    P --> R
    R --> J{"此 Project 已映射到该设备？"}
    J -->|"首次"| K["选择该机上的 Project，保存映射"]
    J -->|"已映射"| V
    K --> V
    V -->|仅保存| C["执行机保存 Topic"]
    C --> T["Topic 卡待开始"]
    T -->|"点运行"| U["执行机处理 Topic /run"]
    V -->|"创建并开始：一次 POST topics/start"| A
    U --> A{"Topic 执行模式"}
    A -->|"直接"| X["入口 Task 与 Session"]
    A -->|"指挥"| Y["指挥官派发同 Topic 的平级 Task"]
    X --> E["执行机上的 Agent 运行，按 Topic 设置共用 worktree"]
    Y --> E
    E --> Q{"需要人处理？"}
    Q -->|"审批或提问"| N["托管机把请求投到原群或频道"]
    N --> W["用户点审批或回复，按 host_id、task_id、request_id 转回执行机"]
    W --> E
    E -->|用户中断| I["等待 Task 进入 interrupted"]
    I -->|继续原 Session| E
    Q -->|"完成"| Z["托管机更新原卡：结果和状态"]
    B -. "飞书可选" .-> L["将专用多维表格绑定到 Space"]
    E -. "进度" .-> L
    Z -. "最终状态" .-> L
    L -. "修改 Topic 标题" .-> O["按行保存的来源定位执行机，校验旧标题后改名"]
```

## 群里的操作

初次绑定选择托管机上的 Project，即该群在 Cala 中的归属。首次换执行设备时再选一次该机的 Project，以后直接复用映射。一次换机只影响当前草稿；点「设为群默认设备」才改变之后的默认值。「改为指挥执行」使用目标机上该 Project 的指挥官配置。

飞书和 Slack 都支持保存、开始、停止、回复、审批和回答。Slack 中每张可操作的 Task 或审批卡单独发在频道内，在该卡的线程中 @机器人即可回复。发送「解除绑定」可解除群或频道关联。已有 Task 的执行设备由其来源决定。断线期间保留原卡，连接恢复后按各主机自己的游标和快照补齐状态。

飞书群里发送「接入表格 <专用 Base 链接>」绑定托管机上的 Space。已映射的远端项目也投影到此 Base。改标题回写原 Topic，在表格中新建的行导入该 Space 的 Inspiration。Slack 使用频道卡片。

## 托管配置

Core 启动时只升级已安装且版本较旧或没有版本号的飞书 / Lark 和 Slack 扩展。源码版在恢复账号前使用本地安装包，发布版在后台下载并校验，失败时保留旧版，下次启动重试。

每个安装只在选定的托管机上配凭据并启动。执行机通过 Core 配对获得远程授权。需要换托管机时先停旧 worker，再在新机器配置安装、执行设备和群绑定。已有卡片关联与游标保存在原安装的 SQLite 中；全新配置会重新投影卡片。各 Core 之间没有主节点选举。

飞书 / Lark 和 Slack 是按需安装的扩展。只在托管账号的 Core 上通过 Setup、设置中的连接页或 `cala extension install feishu`、`cala extension install slack` 安装。两者均可跳过。桌面和浏览器调用相同的 Core API。iOS 仅在「设置 → 高级 → 连接」查看直连 Core 的安装和账号状态。Setup 只配置直连 Core，桌面「设置 → 连接」和 CLI 的 `--host` 可选已配对的托管设备。Core 优先复用已有的专用 Node 或主机上支持 SQLite 的 Node.js。缺少运行时时，首次安装扩展会下载一份专用 Node，两个扩展共用。脚本和运行时存放在 Core 数据目录的 `extensions/connectors` 下，账号凭据仍在原位置。

- [飞书](../connectors/feishu-setup.md)首次扫码使用 `POST /v1/connectors/feishu/setup?draft=default`，已有账号通过 `POST /v1/connectors/feishu/setup?account=…` 恢复连接。用账号路径的 DELETE 停用，重启后仍停用。
- Slack 根据 [manifest](../../connectors/slack/manifest.json) 安装到自己的 workspace，创建带 `connections:write` 的 app-level token，并准备 bot token 与所有者的 Slack user ID。用托管机管理 token 调用 `PUT /v1/connectors/slack/setup`，JSON 包含 `app_token`、`bot_token`、`owner_id`。再用 POST 启动。GET 返回配置及进程状态，DELETE 停用。凭据保存在对应账号目录中的 slack-installation.json。其他账号用 `?account=UUID` 选择。[Slack Socket Mode 文档](https://docs.slack.dev/tools/bolt-js/concepts/socket-mode/)
- 托管机重启时恢复已启用的 worker。托管机离线时，其他执行机仍可运行，等待人类的请求继续保留。两边没有可达网络时，远程操作需要等连接恢复。

## 维护连接器

飞书和 Lark 的机器人资料由托管机上的连接器异步获取。授权、启动、重连和打开连接设置页共用同一个请求与缓存。每个机器人独立计时，间隔统一由 [profileInterval](../../connectors/feishu/profile.js) 定义，默认 5 分钟。设置页读取本地资料，刷新意图随已有的绑定查询交给连接器。资料获取失败时保留上次结果，账号 ID 和绑定不变。

飞书 / Lark 和 Slack 扩展共用根目录 `Cargo.toml` 中的 Core 版本号。更新扩展产物时先递增该版本号并更新 `Cargo.lock`，再在已安装桌面端依赖的仓库根目录运行以下命令。将 `connectors/dist` 下两个脚本与源码一起提交。

```sh
npm ci --ignore-scripts --prefix connectors/feishu
npm ci --ignore-scripts --prefix connectors/slack
node desktop/build-connectors.mjs
cargo build --locked
npm test --prefix connectors/feishu
npm test --prefix connectors/slack
```

双 Core 测试使用独立目录、真实配对和 HTTP 转发，平台消息及 Agent 使用测试适配器。
