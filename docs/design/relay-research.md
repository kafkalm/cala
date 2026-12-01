# Cala 自有 Relay 值不值得做？

**建议先测线路，再决定是否提供托管中继。** 个人使用，一台新加坡节点的预算可从每月 **US$7** 起。开发工作主要在两端的身份验证、字节流承载和断线恢复。对公网中继只增加一个 URL，无法保护经过它的设备令牌和项目内容。

## 两个产品怎么做

| | Orca Cloud | Paseo |
|---|---|---|
| 流量走哪 | 在 Cloud Relay 路径，两端主动连接同一 cell。director 分配 host、协调迁移，业务帧由 cell 转发 | 支持直接连接，也支持双方主动连接 relay。生产使用独立 Elixir 项目。节点协调归属，升级请求交给拥有会话的节点，数据帧留在该节点 |
| 控制和数据 | director 处理分配，cell 配对双方连接并转发。生产持久化使用 PostgreSQL，部署配置另在私有仓库 | daemon 维持控制 WebSocket，有客户端加入时按 connectionId 建数据 WebSocket，客户端离开便关闭 |
| 信任如何建立 | Host 使用 X25519 身份。邀请凭据、恢复凭据和端到端加密承担不同职责 | 扫码带入 daemon 公钥。新版端点协商 Noise NK，在验证对端后通过加密通道传设备凭据。旧客户端有兼容模式 |
| Cala 可取之处 | 双方都只需出站 443。多节点分配和迁移可以等到出现实际需求 | 复用按需数据连接和端点加密。单节点即可验证，不需要引入 Elixir 集群 |

来源：[Orca Cloud 架构与代码入口](https://github.com/stablyai/orca/tree/main/cloud)、[Orca 客户端协议维护记录](https://github.com/stablyai/orca/issues/9957)、[Paseo 架构和生产部署说明](https://github.com/getpaseo/paseo/blob/main/docs/architecture.md)、[生产 Relay](https://github.com/getpaseo/paseo-relay)、[控制与数据连接代码](https://github.com/getpaseo/paseo/blob/main/packages/server/src/server/relay-transport.ts)、[端点安全协议](https://github.com/getpaseo/paseo/blob/main/docs/relay-endpoint-security.md)。

## Cala 怎么接

```text
同一可信局域网    客户端 Core ─────────────────── Host Core
跨网且启用 Relay  客户端 Core ── WSS → Relay ← WSS ── Host Core
                            └──── 端到端加密 ────┘
```

1. **配对。** Host 生成长期身份密钥，邀请携带公钥指纹与短期一次性凭据。客户端先验证指纹绑定的加密通道，再在通道内完成现有设备授权。老配对缺少指纹时，在可信配对路径补录。Host 按现有规则撤销设备。
2. **选路。** Core 已并行探测可信 LAN 和配置的远程端点，为 LAN 保留 300 ms 优先窗口。保留现有选择逻辑，将 Relay 设为可选跨网后备。手机、桌面及浏览器预览继续通过各自的 Core 或演示适配层，不在 UI 各写一次拨号策略。
3. **业务。** Host 保持出站控制连接，按需开放加密数据连接。用成熟协议库在两端建立认证字节流，再承载现有 HTTP、流式响应和 WebSocket 升级。预览资源和热更新也计入流量。转发沿用原设备授权边界。连接断开后重新建链，执行状态从 Host 恢复；已发出的写操作不能盲目重发。
4. **隐私与运维。** Relay 能看到 IP、会话标识、上线时间和流量大小。设计目标是让设备令牌、终端、文件和预览正文只在端点解密。单节点只留在内存中的配对连接及汇总指标，限制队列并对慢连接施加背压。节点重启会中断在线会话，Host 上已启动的任务继续运行。

对应实现入口：[路由监督](../../crates/cala-core/src/peers/route.rs)、[字节流](../../crates/cala-core/src/peers/stream.rs)、[现有配对](../../crates/cala-core/src/api/pairing.rs)、[预览代理](../../crates/cala-core/src/api/ports.rs)。

## 一个月多少钱

以 2026-12-01 核到的公开标价、单台 Linux 节点整月运行估算，币种美元。AWS 新加坡 US$7 含公网 IPv4、1 GB 内存及 2 TB 月配额；香港同档配额减半。**入站和出站共同消耗配额，超额后只对符合条件的出站收费**，新加坡 US$0.12/GB、香港 US$0.09/GB。Fly 新加坡 1 GB 共享机器以官方示例 US$8.50/月估算，公网出站 US$0.04/GB，入站免费。[AWS 套餐](https://aws.amazon.com/lightsail/pricing/)、[AWS 流量规则](https://docs.aws.amazon.com/lightsail/latest/userguide/amazon-lightsail-faq-data-transfer-allowance.html)、[Fly 价格与新加坡示例](https://fly.io/docs/about/pricing/)。

| 月活用户 | 每人每月实际经过 Relay | Relay 月出站 | AWS 新加坡 | AWS 香港 | Fly 新加坡 |
|---|---:|---:|---:|---:|---:|
| 1 人，个人开发 | 2 GB | 2 GB | $7 | $7 | $8.58 |
| 100 人，轻量使用 | 2 GB | 200 GB | $7 | $7 | $16.50 |
| 1,000 人，同样用量 | 2 GB | 2,000 GB | 约 $127 | 约 $142 | $88.50 |

估算取 1 TB ≈ 1,000 GB。假设每转发 1 GB，节点接收、发出各约 1 GB，两者随时间均匀消耗配额。新加坡约转发 1,000 GB 耗完配额，香港约 500 GB。1,000 人场景的新加坡费用为 7 + (2,000 − 1,000) × 0.12。表中忽略协议开销、税费、域名、备份和人工，也未验证 1 GB 内存机器的峰值并发能力。直连流量不进账单。一次传送 500 MB 预览资源，相当于用掉上述单人月预算的四分之一。

## 决策前要测什么

- **线路。** 在大陆移动、联通、电信的真实宽带和蜂窝网络上，用同一 Host、同一组终端和预览负载，对比香港、新加坡与现有远程入口。覆盖白天与晚高峰，记录 WSS 建连成功率、交互往返 p50/p95、大资源吞吐、长连接断开、Wi-Fi/蜂窝切换后的恢复时间。当前没有这些实测，地理距离不能代替结果。
- **容量。** 用实际打包版本测闲置 Host 控制连接、同时在线设备、慢客户端和预览尖峰。记录峰值内存、节点收发字节、每月每用户 Relay 流量。再用实际值重算上表。
- **投入。** 工程范围包括双方协议与配对迁移、Core 接入、重连与撤销测试、跨网验收和部署运维。粗估一名熟悉 Core 的工程师，单节点可演示原型 3–5 人日，达到可邀测水平合计约 2–4 人周；这是假设复用成熟加密库的规划估值。购买或部署新服务须由项目负责人确认。
