# 在 Cala 接入飞书或 Lark

向 Cala Bot 说「连接飞书」或「连接 Lark」。Cala 自动安装共用扩展，在同一会话显示对应平台的二维码。用对应的 App 扫码并确认，Cala 自动核实连接。两个平台可以同时在线，凭据和群绑定各自独立。

也可以在 Setup 的「连接器」或「设置 → 连接」中安装「飞书 / Lark」扩展。扩展包含官方 SDK 和二维码库。也可在托管机上运行 `cala extension install feishu`。安装和扫码授权是两个独立操作。

每个飞书或 Lark 账号对应一个企业自建应用和一位操作用户。机器人通过官方 SDK 发起出站长连接。

## 在 App 扫码连接

在设置的连接页选中托管设备，在「飞书 / Lark」标题栏点击「添加机器人」，选择飞书或 Lark。也可以从桌面菜单「飞书 / Lark」选择平台。用对应的 App 扫描 Cala 显示的二维码，在手机上新建应用或选择已有应用，然后确认授权。Host 保存应用身份并核对线上订阅。如果已有应用缺少订阅且无法自动更新，请在开放平台把事件和回调设为长连接，订阅「接收消息」和「卡片回传交互」，发布后重试。若其他服务仍在接收该应用的消息，建议新建应用，以免影响原服务。App 显示「已连接」后，将机器人加入项目群。若租户需要管理员批准，批准后重新点连接，Host 会接着配置同一应用。

桌面可通过 CALA_URL / CALA_TOKEN 连接远程 Host，扫码凭据只保存在 Host 数据目录（Unix 文件权限 0600）。重启 Host 后会自动启动已配对的连接器。原有显式配置 CALA_FEISHU_WORKER 的部署可沿用。

## 授权范围

扫码接入只申请应用身份权限。

| 权限 | 用途 |
| --- | --- |
| `application:application:self_manage` | 核对本应用的授权、已发布版本和订阅 |
| `im:chat:read` | 在 Cala 显示群名 |
| `im:message.group_at_msg:readonly` | 接收群里用户 @ 机器人的消息 |
| `im:message.p2p_msg:readonly` | 接收用户直接发给机器人的私聊消息 |
| `im:message:send_as_bot` | 用机器人身份回复和更新消息卡片 |

普通接入不查询企业信息。开启雷达读取群历史时才申请 `im:message:readonly` 和 `im:message.group_msg`。下载消息附件需要[消息读取权限](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/message-resource/get)，读取被引用的原文也受应用已有权限限制。升级不会撤销已有应用的权限。

## 私聊个人 Cala Bot

将机器人设为个人 Cala Bot 后，扫码绑定的本人可以直接发文字，机器人在同一私聊里回复。无需 @、`/ai` 或个人账号授权。项目机器人不处理私聊。旧应用如果缺少私聊权限，请断开后重新连接同一机器人，扫码补授权。

在与其他人的会话中使用 `/ai` 需要另行授权，用于搜索本人发出的指令、读取对应消息和确认会话范围。只有开启以本人身份回复原会话时才申请 `im:message` 和 `im:message.send_as_user`，发送前由本人确认。

## 群内使用

在 Cala 为项目机器人选择项目、绑定群，再把机器人加入群。桌面「飞书 / Lark → 管理绑定」也可以从剪贴板读取群 ID，绑定或解绑项目群。

在群里发送「@机器人 调查登录超时」即可发起任务。要继续同一任务，请回复任务卡并 @ 机器人。普通群消息不会触发指令。

## 验证

维护连接器时，参照[连接器构建步骤](../design/connector-execution.md#维护连接器)更新 Core 内置的脚本。

先 `cargo build --locked`，再从仓库根目录运行 `npm test --prefix connectors/feishu`。测试使用真实 Cala Core、测试 CLI 和模拟飞书接口。真实租户需验证群内 @、卡片回传和长连接重连。[飞书应用 SDK](https://github.com/larksuite/node-sdk)

在设置的连接页扫码后，Cala 自动识别名称和操作者。飞书和 Lark 各有一个默认账号。已限定账号的 Space 可在设置中选择新增的连接。多个 Space 可共用同一账号。切换账号后，原账号的绑定暂停同步，切回原账号可继续使用。

启用期间，Core 负责在进程退出后重试，间隔从 1 秒递增到 60 秒。手动断开后保持停用。
