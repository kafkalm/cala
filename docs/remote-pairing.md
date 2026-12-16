# Cala Pair 与 Remote

## 使用动线

- 已配对的手机：设置 → 邀请新设备。已配对的电脑：设置 → 设备 → 选择在线的远端电脑 → 邀请新设备。弹窗标题标明目标主机。新设备使用自己的凭据，以后无需邀请方在线。
- 同一主机同时只显示一个有效码。关闭窗口可重新查看，取消配对会让所有设备上的当前码失效。成功后可点「继续邀请」。

- 控制端：设置 → 设备 → 添加设备 → 输入或直接粘贴 8 位配对码 → 自动连接并选中新设备 → 打开项目。若需要双向控制，在填完配对码前打开「允许对方操控本机」。
- SSH：添加设备 → 通过 SSH 连接 → 输入 SSH 别名或 `user@host` → 打开项目。
- 首次启动只配置本机。进入工作区后，从设置 → 设备添加远程电脑。
- 在电脑「设置 → 设备 → 配对码」打开「允许其他设备连接」。配对码 5 分钟内有效，可以复制或取消。手机点「连接电脑」，输入或长按粘贴 8 位码。
- 连接完成后可以选择当前 Space 中的远程项目，或输入远程目录创建项目。

短码替代之前的“邀请 JSON”入口。原始邀请 API 保留，兼容已有客户端。

## 部署与选路

```text
Cala Core ── https://cala.now/v1/pair/* ───────────────────┐
                                                       ├─ Cala Pair / Durable Object
Cala Core ── https://cala.net.cn/v1/pair/* ── Nginx 转发 ──┘       同一份临时记录

配对成功 ── 既有 LAN / SSH / Cala Relay / Tunnel 选路 ── 目标 Core
```

Cala Pair 在现有 `cala-connect` Worker 中使用独立路由和 SQLite-backed Durable Object。国内服务器不存配对数据库。Core 探测两个 HTTPS 入口，先使用可达且响应更快的入口，网络或上游错误时尝试另一个。它不改变 Cala Relay 的偏好或连接状态。

Worker 配置：[wrangler.jsonc](../infra/cloudflare/wrangler.jsonc)。国内配置：[cala-pair.nginx.conf](../infra/cloudflare/cala-pair.nginx.conf)。存储 API 依据 [Cloudflare Durable Objects 文档](https://developers.cloudflare.com/durable-objects/api/sqlite-storage-api/)。

国内 Nginx 配置只增加 `/v1/pair/`，原有 Relay `location /` 不变。阿里云服务器使用 `/etc/pki/tls/certs/ca-bundle.crt`、TLS 校验深度 3，以及 IPv4 DNS 解析。`PAIR_PROXY_SECRET` 仅存在于 Worker secret 和服务器 `/etc/nginx/cala-pair-secret.conf`，用于验证代理传来的客户端 IP；不放入仓库。

## 生命周期

1. Core 创建原有一次性邀请，将临时邀请和设备名登记到 Cala Pair。
2. Pair 使用密码学随机数分配 8 位数字码，保留前导零；登记请求可按 owner 重试。
3. 输入短码后，控制端通过 Pair 取回邀请，复用既有主机身份验证与连接路径。
4. 目标 Core 在 SQLite 事务中一次性消费邀请，签发设备凭证。Pair 不保存设备长期凭证。
5. 查询本身不消耗短码，目标暂时离线时可以重试。成功后原始邀请已不可再次消费。
6. 取消时立即删除 Core 的授权邀请，并尝试删除 Pair 记录。Pair 记录最多存在 5 分钟，alarm 清理过期记录。每个客户端 IP 每分钟最多 30 次注册/解析/删除请求。

目标点击允许连接时，如果未配置地址，Core 自动启用实际默认网卡上的 LAN 监听并保存该选择；普通启动仍默认仅监听 loopback。重启会恢复已启用的 LAN 访问。现有远程地址、Relay 配置会继续进入邀请。短码发现不替代网络传输：跨公网连接仍需要可用 Relay/Tunnel 或 SSH。

## 接口与配置

| 接口 | 用途 |
| --- | --- |
| Worker `POST /v1/pair/codes` | 注册临时邀请，返回短码和过期时间 |
| Worker `POST /v1/pair/resolve` | 解析短码 |
| Worker `DELETE /v1/pair/codes` | 用 owner 撤销记录 |
| Worker `GET /v1/pair/health` | 可达性探测 |
| Core `GET/POST/DELETE /v1/pairing/code` | 查询、生成、取消目标主机的短码，Host 和所有已配对设备均可用 |
| Core `POST /v1/peers/code` | 以短码连接另一个 Core；需管理凭证 |
| Core `POST /v1/pairing/code/claim` | 浏览器兑换当前页面所属 Core 的短码；不能配对第三方主机 |

- `CALA_PAIR_URL`：覆盖 Pair 入口，用于自托管或本地测试。
- `CALA_DEVICE_NAME`：覆盖 Pair 显示的电脑名；默认使用系统主机名。
- `CALA_SSH_RELEASE_BASE_URL`：覆盖 SSH 下载源；默认 `https://github.com/kafkalm/cala/releases/download`。仍按版本和平台选择二进制并验证 SHA256。

Web 与桌面共用页面和 API。管理其他 Core 的操作仍需要宿主管理凭证，普通浏览器配对凭证不获得跨主机管理权限。iOS 通过 Cala Pair 解析 8 位码，使用邀请中的局域网或 HTTPS 地址连接目标主机。调试时可用 `CALA_PAIR_URL` 指向同一个本地 Worker。

## 验收

2026-12-09：

- Rust：82 passed，1 ignored。
- 真实 Workers 本地运行时 + 两个 Core：自动 LAN、短码、一次性消费、远程创建项目、撤销、过期、重复登记、限流、浏览器目标身份绑定。
- 真实 Chromium + Electron：短码连接、项目导航、浏览器兑换、目标显示/取消短码、无效码、键盘焦点、窄窗和深色；首次启动 Remote 完成后跳过本机配置。
- 真实 OpenSSH：空主机下载、校验失败拒绝、连接、重连、重启恢复与解除配对；下载不可用时已有 Core 仍可连接。
- 阿里云无代理实测：国内登记 → 海外解析/撤销 → 国内 404；国内 health 5/5 成功，中位数 1.266 秒。Nginx 和 Cala Relay 均 active。

复现：

```sh
npm --prefix desktop run build
cargo build -p cala-core
cargo test -p cala-core
node --test infra/cloudflare/worker.test.mjs
# 另一个终端启动真实本地 Durable Object：
npx wrangler dev --config infra/cloudflare/wrangler.jsonc --port 8799
node scripts/smoke_pair.mjs
node scripts/smoke_remote_ui.cjs
# 需要临时 Python 环境安装 asyncssh：
python scripts/smoke_ssh.py
```

截图： [添加设备](design/proposals/remote-flow/implemented-web-code.png) · [SSH](design/proposals/remote-flow/implemented-web-ssh.png) · [打开项目](design/proposals/remote-flow/implemented-web-projects.png) · [目标端](design/proposals/remote-flow/implemented-desktop-allow.png) · [窄窗](design/proposals/remote-flow/implemented-web-narrow.png)。
