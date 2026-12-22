# Cala 托管 Relay 协议

自建 Relay 仍可单独使用 [静态密钥](self-hosting.md)。托管线路由主机主动开通。Core 和 Relay 都不内置账号域名。客户端继续使用 v2 邀请和原来的证书校验，配对与撤销设备权限仍归目标 Core。

## 在主机开通

使用已有账号密钥，在连接本机 Core 的终端执行。将示例地址换成实际账号服务入口。CLI 在终端隐藏输入，也可从标准输入读取密钥。

```sh
cala cloud connect https://account.example.org
cala cloud status
```

每台电脑只能同时使用一条 Relay。已有自建线路时，先移除原线路。开通后在「设置 → 设备」生成新邀请。已配对设备需要新邀请才能取得新线路。续签和主机重启会保留原路由。

运行 `cala cloud disconnect` 释放名额。若 Cloud 暂时无法访问，恢复后重试。服务端停用账号或撤销主机后，既有租约可以使用到本次到期。其他访问路径和本地任务保持可用。

## 可审计的接口

[主机管理接口](../crates/cala-core/src/api/remote_routes.rs)只接受本机管理凭据。对 `/v1/pairing/cloud` 发送 POST `{url,account_key}`、GET 或 DELETE，分别开通、查询和释放名额。GET 返回 `enabled`，启用时还返回 `connected,url,relay_url,route`。桌面端将托管 Relay 显示为只读。开通会验证实际控制连接，失败时尝试释放刚登记的名额。

[Core 的 Cloud 客户端](../crates/cala-core/src/relay/cloud.rs)通过 HTTPS 发送 Bearer 凭据。回环测试可用 HTTP。

| 账号服务接口 | 凭据 | 输入和结果 |
| --- | --- | --- |
| `POST /v1/hosts` | 账号密钥 | 发送 `{name}`，返回 `{route,relay_url,host_token}`。409 表示账号名额不足，503 表示没有可分配节点 |
| `POST /v1/lease` | 主机续签凭据 | 返回 `{token,expires_at}`，时间为 Unix 秒 |
| `DELETE /v1/host` | 主机续签凭据 | 释放当前主机 |
| `GET /v1/account` | 账号密钥 | 获取账号名额、到期时间和已登记主机 |
| `DELETE /v1/hosts/{route}` | 账号密钥 | 移除本账号下指定主机 |

Core 的 `remote.env` 以 `CALA_CLOUD_HOST` 保存服务地址、固定路由和本机续签凭据。请按密钥文件保管。账号密钥仅在登记时使用。邀请只包含 Relay 地址、路由和主机公开证书。Pair 和 Relay 不接收账号密钥或续签凭据。

## Relay 如何验签

在 Relay 设置下列三项。可与 `CALA_RELAY_HOST_KEYS` 并用。不要将签发私钥交给 Relay。

| 环境变量 | 内容 |
| --- | --- |
| `CALA_RELAY_ISSUER` | 签发方的规范 origin，对应 `iss` |
| `CALA_RELAY_AUDIENCE` | 该 Relay 节点的规范 origin，对应 `aud` |
| `CALA_RELAY_PUBLIC_KEY` | Ed25519 公钥的 32 个原始字节，以无填充 Base64URL 编码 |

[验签代码](../crates/cala-relay/src/admission.rs)使用紧凑 JWT。头仅含 `alg=Ed25519` 和 `typ=cala-relay+jwt`。签名覆盖编码后的头和载荷。载荷包含字符串 `iss,aud,sub` 和整数秒 `iat,exp`。其中 `sub` 是 64 位小写十六进制路由。签发时间最多超前 5 秒，有效期最多 900 秒，到期立即失效。算法命名和用途隔离参见 [RFC 9864](https://www.rfc-editor.org/rfc/rfc9864.html) 和 [RFC 8725](https://www.rfc-editor.org/rfc/rfc8725.html)。

[主机](../crates/cala-core/src/relay/mod.rs)用租约作为 Bearer 打开 `/control` 和 `/attach/{id}`，在剩余有效期经过约 60% 至 75% 时重新申请，并以文本帧在控制连接上发送新租约。[Relay](../crates/cala-relay/src/main.rs)只接受同一路由的续签。该连接关联的数据通道沿用更新后的期限。控制连接中断后，原有通道最多保持到上次到期时间。访问端入口仍为 `/dial/{route}`。

每个 Relay origin 对应一个独立路由表。控制、拨入和接入必须命中同一节点。不要将三个请求独立轮询分发。Relay 只在本地验签，转发路径无需请求 Cloud。
