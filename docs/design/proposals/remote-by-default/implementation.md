# Cala Mesh 与 Cala Bot · 运行与验收

2026-12-18 · [架构图](README.md) · [桌面实测](mesh-desktop.png) · [iOS 模拟器实测](mesh-ios.png) · [iOS 动态列表](mesh-activity-ios.png) · [移动端任务卡](mesh-task.png) · [移动端审批](mesh-approval.png)

[桌面邀请](pair-invite.png) · [控制方向动图](pair-info.gif) · [权限说明](pair-info.png) · [双向确认](pair-confirm.png) · [iPhone 首次配对](pair-info-ios.png) · [iPhone 邀请](pair-ios.png)

点配对界面的 ⓘ 查看动图。光点从发起操控的设备移向目标，目标收到时亮起。开启系统的「减少动态效果」后，保留方向箭头。图示表示操控权限，实际通信可能经其他设备中转。

## 从手机给 Mac mini 发任务

1. 两台电脑都升级 Core 和桌面端。MacBook 打开「设置 → 设备 → 配对码」，默认选中 **Cala Mesh**。Mac mini 在「添加设备」中输入 8 位码，确认设备名称后点「配对并互相操控」。
2. MacBook 点「继续邀请」，iPhone 点「连接电脑」并输入新码。此后 iPhone 可以从「设置 → 高级 → 邀请新设备」向 MacBook 申请同样的配对码，默认选中 Cala Mesh。已有配对在接受访问的电脑上选择对应设备，打开 **Cala Mesh**。两台电脑互相访问时，两边都要授权。旧配对不会随升级自动获得权限。
3. 在 iPhone 的项目列表选择带 **Mac mini** 的项目，点新建 Topic。也可以打开海鹦，直接说「让 Mac mini 跑回归测试」。点对话中的任务卡进入目标会话并处理审批。打开「动态」时，第一行显示任务名，第二行显示项目和执行设备。「待审批」以琥珀色胶囊标出，点击整行都能进入审批。

**开启 Mesh 表示信任这台个人设备访问共享工作区和 Bot 历史。** 当前按设备授权，包含已有的 Bot 对话。需要隔离私人历史或共享服务器时，保留普通配对。在启用了 Mesh 的主机上，普通配对只保留本机看板等原生入口，不能读取个人 Bot 时间线。

```mermaid
flowchart LR
  P["iPhone"] -->|"已取得 mini 凭据且可达"| B["Mac mini · 执行任务"]
  P -->|"配对或经入口访问"| A["MacBook · 入口"]
  A -->|"代发或 Bot 派发"| B
  A -->|"对话与委托"| T["同一条 Cala Bot 时间线"]
  B -->|"对话与任务状态"| T
```

## 归属和恢复

| 操作 | 行为 |
|---|---|
| 连接 | 入口提供获准的目标和一跳邻居。个人设备按目标发请求。只允许一次 Core 代转，Relay 是传输信道。 |
| 直达 | iPhone 通过入口取得邀请，再向目标本机兑换凭据，保存在钥匙串。入口离线后，并行探测已取得凭据的目标。尚未建立独立线路的设备需要恢复入口。 |
| 开新对话 | Cala Bot 是一个常驻的系统 Topic，聚合各 Core 的原生记录。项目上下文决定目标，普通新委托默认由入口受理。入口离线时无项目的新委托可由可达设备受理。 |
| 接着聊 | 原消息、追问、委托和计划保留原机。各来源独立翻页、补读和更新。原机离线不自动迁移委托。已在其他电脑启动的任务可继续运行。 |
| 断线核对 | 相同操作编号在同一目标核对结果。更换入口或直连后可查回原任务。Bot 的操作权限仍受限制，审批由用户处理。 |
| 记忆 | 互相授权的电脑同步明确保存的全局记忆。并发修改保留冲突，待选定后恢复使用。删除也会同步。项目和空间级记忆留在原机。 |

## 本轮实测

在同一台 Mac 上启动独立 Core 进程，每台单独使用数据库、凭据和端口。配对服务、Relay 和流量都在本机。测试 Agent 给出确定的工具调用，运行真实 Cala CLI、任务、审批和界面。测试未调用线上模型。

| 环境 | 已验证 |
|---|---|
| Electron、Chrome | 同一时间线合并两台电脑的委托，手机发起、桌面回复，打开远端审批。移动端任务卡和审批截图使用 Chrome 加载 iOS 工作区资源。 |
| iPhone 16 模拟器 · iOS 18.3 | 配对、手机邀请、Bot 导航、[在 Bot 输入指令并点开 Mac mini 审批卡](mesh-ios.png)、从项目页新建远端 Topic。强制入口走 Relay，断开入口后恢复钥匙串、核对原任务、审批至完成，重载 WebKit 后发送消息，目标只收到一次。 |
| 3 个 Core | 短码与反向授权、旧配对升级、拒绝越权、经一台电脑向第三台电脑启动任务、已有 Topic 新增会话、撤销手机直连凭据。 |
| 20 个 Core | 20 个同名默认项目的标识互不冲突。独立演练一跳派发、离线记忆冲突、选择和删除。 |
| 回归 | 合并主线后，Rust 工作区 138 项通过、3 项忽略，桌面 109 项通过。桌面与 iOS 资源构建、三组 TypeScript 检查和 Clippy 通过。iOS 原生 6 项在合并前通过，合并后单独复测 Mesh。 |

**边界**　仍需在物理 iPhone、独立电脑及公网环境验证蜂窝切换、Tunnel 和 SSH。v2 邀请支持在 WebSocket 内校验证书并加密，旧 v1 直连沿用原有 HTTP 配置。未覆盖按会话选择共享、任意多跳和跨机器迁移运行中线程。[完整清单](validation.md)区分设计目标与本轮验收。

## 复测

在仓库根目录、已安装桌面与浏览器依赖的环境执行。短码用例需要按 [Pair 验收](../../../remote-pairing.md) 在 8799 端口启动本地 Pair。界面测试使用 Electron 和 Google Chrome。

```sh
npm --prefix desktop run build
npm --prefix desktop run typecheck
npm --prefix desktop test
cargo build --locked --bins
cargo test -p cala-core
python3 scripts/smoke_mesh.py --pair --ui
python3 scripts/smoke_mesh.py --scale
```

iOS 启动 `python3 scripts/smoke_mesh.py --pair --ios`，使用[专用模拟器](../../../../ios/README.md)运行 `CalaTests/MobileHostTests/testMesh`。该路径验证首次输码、权限说明、两种邀请和远程任务。切换到 `python3 scripts/smoke_mesh.py --ios --relay` 可复测中继与断线恢复。短码测试需要本地 Pair。

数据库升级至 v14。升级前保留原数据备份。旧版本不能打开新库。关闭 Mesh 授权无需降级数据库。
