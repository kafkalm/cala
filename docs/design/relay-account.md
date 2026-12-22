# Cala Relay 与 Cala Account 怎么拆

评审提案 · 2026-12-22 · [Pair 和 Relay 的独立构建与自建说明](../self-hosting.md)。已实现的主机开通和验签规则见[托管 Relay 协议](../cloud-relay.md)。跨设备发现和线上发布流程仍为建议。

**先用两个仓库。公开仓库产出唯一的 Relay 镜像，私有仓库部署它，另行运行 Cala Account。** 用户自建时可以跳过整个私有仓库。官方可以单独发布和回滚 Relay，无需发布桌面端或 iOS。

```mermaid
flowchart TB
    subgraph cloud["cala-cloud · 私有"]
      account["Cala Account · 主机名额与有效期"]
      deploy["官方部署"]
    end
    subgraph publicCode["cala · 开源"]
      phone["iPhone"] <-->|密文| relay["Cala Relay · 验凭证与转发"]
      relay <-->|密文| host["主机 Core · 授权设备"]
    end
    account -.->|给主机签发短期线路凭证| host
    deploy -.->|按摘要部署公开镜像| relay
```

主机开通官方线路时登录。已配对的 iPhone 仍用自己的设备凭据。新手机即使登录同一账号，也只能发现主机，首次控制仍需主机授权的邀请。自建、局域网和自配 HTTPS 都不依赖 Cala Account。

**什么时候值得再拆一个公开仓库？** 现在 Relay 只有一个 Rust 入口，协议变更常需同步验证 Core 和 iOS。在同一个提交里改协议和测试最省事。等到有人要独立维护 Relay，或者多个实现需要单独发布协议，再按 Paseo 的方式拆出公开的 `cala-relay` 仓库。

## 三个项目各借鉴什么

| 项目 | 公开代码与部署边界 | 适合 Cala 的部分 |
| --- | --- | --- |
| Paseo | [主仓](https://github.com/getpaseo/paseo/blob/455d1d18aca18901670bf03d770302e6192d3dca/docs/architecture.md#L186-L205)负责端点加密和配对。生产用独立公开的 [Elixir Relay](https://github.com/getpaseo/paseo-relay/tree/b009342038f631607b325811dcbf3d2f788b8580)，[发布路由的校验](https://github.com/getpaseo/paseo-relay/blob/b009342038f631607b325811dcbf3d2f788b8580/lib/paseo_relay/admission.ex)也公开。可选 Hub 另行连接。 | 服务可独立实现。端点自己验证对方，转发节点无需理解业务。 |
| Orca | [公开主仓的 cloud/](https://github.com/stablyai/orca/blob/28fc506f60b739e6dba4a462d4bfe7a735d38d08/cloud/README.md)包含协议与运行时。director 分配主机，cell 转发流量。私有 orca-cloud 固定公开源码版本，管理部署和运维。 | 最接近 Cala。先复用仓库划分，单节点时省去分配与迁移服务。 |
| T3 Code | [infra/relay](https://github.com/pingdotgg/t3code/tree/8f67db2c2cbb038529c31faf5eff10db4deef9d1/infra/relay)公开了账号关联、连接凭据、隧道分配和部署代码。[常规 HTTP 和 WebSocket](https://github.com/pingdotgg/t3code/blob/8f67db2c2cbb038529c31faf5eff10db4deef9d1/docs/internals/06_t3-connect.md)访问环境隧道域名，绕过 Relay Worker。自动化 webhook 有转发例外。 | 借鉴主机目录和线路开通。T3 默认允许同账号设备接入，[可另开设备审批](https://github.com/pingdotgg/t3code/blob/8f67db2c2cbb038529c31faf5eff10db4deef9d1/docs/user/remote-access.md#L35)。Cala 继续由目标 Core 授权。 |

## 代码放在哪里

| 归属 | 放什么 | 依赖边界 |
| --- | --- | --- |
| 公开 `cala/crates/cala-relay` | [独立中继程序](../../crates/cala-relay/src/main.rs)包含主机准入、三条 WebSocket 路由和转发。后续增加的用量计量和日志字段也应公开。 | 单独构建，脱离 [Core 的网页打包脚本](../../crates/cala-core/build.rs)。无账号数据库、私有 SDK 或官方专用插件。 |
| 公开 `cala` 的 Core 与客户端 | [主机身份与加密](../../crates/cala-core/src/relay/mod.rs)、[选路与证书信任](../../crates/cala-core/src/peers/mod.rs)、[iOS 通道](../../ios/Cala/MeshChannel.swift)、[邀请与设备撤销](../../crates/cala-core/src/api/pairing.rs)、[Mesh 授权](../../crates/cala-core/src/api/mesh.rs)。也公开账号客户端的请求字段和线路凭证格式。 | 各端共用协议样例和兼容测试。现有 [accounts](../../crates/cala-core/src/api/accounts.rs) 管模型订阅，与 Cala 登录分开。 |
| 公开 `cala/crates/cala-pair` | [独立短码程序](../../crates/cala-pair/src/main.rs)负责 8 位短码登记与解析。与 [Worker](../../infra/cloudflare/pair.mjs) 共用接口回归。 | 配对后重连不查 Pair。官方账号服务无需接收邀请。 |
| 私有 `cala-cloud` | 账号登录、主机归属、套餐与名额、签发线路凭证、官方域名、密钥、部署和回滚。以后如恢复托管 Tunnel，供应商开通逻辑放这里。 | 只消费公开镜像。账号库只存业务需要的账号与主机绑定、权益、必要的汇总用量。设备令牌、主机证书私钥、项目与会话正文留在端点。 |

## 上线顺序

1. **先拆构建。** 保留自建的静态主机密钥、原域名和现有三条路径。把 [Relay 端到端测试](../../scripts/smoke_relay.py)加入公开 CI。让同一镜像在无账号服务时跑通两端连接、重启与撤销。先用自己的节点验证，不要求开放官方注册。
2. **再接账号。** 只给开通托管的主机签发短期凭证。Relay 用配置的公钥在本地核验签发方、目标服务、路由和有效期。主机用它访问 `/control` 和 `/attach/{id}`。访问端沿用 `/dial/{route}`，知道路由只够发起连接。目标 Core 仍会校验设备凭据。Relay 的准入和用量统计代码保持公开，账号服务决定谁能续期。
3. **最后做跨设备发现。** 主机可以把线路地址通过已认证通道更新给已配对设备。新设备从目录找到主机后仍需配对。停用托管时停止续签，租约到期后关闭该线路的控制和数据连接。保留本地任务、配对与其他线路。账号服务短时不可用时，已有有效租约继续使用。

**迁移时保留路由。** 目前主机与 Relay 都从静态密钥计算 `route`，桌面和 iOS 会保存它。如果直接用每次刷新的凭证计算路由，手机仍会拨旧地址。托管时让凭证携带稳定的路由标识，续期只换凭证。已有主机迁移时核验原有归属并沿用原路由、入口和主机证书。不能仅凭账号声明接管旧路由。

## 用户如何验证

- **能独立运行。** 公开构建文件、自建示例、协议说明和测试。禁用公共 Pair、断开官方账号服务后，用邀请链接和自建 Relay 完成配对、远程操作和撤销。
- **能核对发布物。** 公开 CI 发布源码提交、[镜像摘要](https://docs.docker.com/dhi/explore/security-concepts/digests/)和[构建来源证明](https://docs.github.com/en/actions/concepts/security/artifact-attestations)。私有部署按摘要拉取，公开各节点声明使用的版本。来源证明可以核对发布物与源码的关系，无法单独证明线上进程运行的内容。
- **能看清信任边界。** Relay 能观察 IP、路由、时间和流量大小。v2 客户端按邀请验证主机证书，主机验证设备凭据，业务内容在端点加解密。短码 Pair 另可读取最长 5 分钟的原始邀请，包括一次性凭据和主机证书。若要求邀请从未上传，应在生成前禁用短码登记，通过可信渠道传递邀请链接。登记之后再复制同一邀请的链接，无法消除这次上传。
