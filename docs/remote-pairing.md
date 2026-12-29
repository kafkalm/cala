# Cala Pair 与 Remote

## 连接设备

在被访问的电脑打开「设置 → 设备 → 配对码」。在 iPhone 上打开 Cala，点「连接电脑 → 扫码配对」，将数字上方的图像对准取景框。识别后自动连接。也可在手机「连接电脑」或另一台电脑的「添加设备」中输入或粘贴 8 位码。点「复制配对码」可复制数字。

短码服务关闭、登记失败或 5 秒内未获得有效短码时，窗口显示缩略的邀请 URL。点「复制链接」会复制完整地址。另一台电脑选择「添加设备 → 通过链接配对」。打开时自动填入剪贴板中的 Cala 配对链接，剪贴板没有匹配的链接或无法读取时可手动填写。点「继续」，核对主机与控制方向后确认。iPhone 点配对码下方的「粘贴链接」，也可长按输入框粘贴。有效期从主机签发邀请时算起，为 5 分钟。主机在兑换时校验过期时间。成功兑换、取消或切换控制模式都会使原邀请失效。过期后点「重新生成」，已配对设备不受影响。请只发给要授权的设备。

| 想做什么 | 需要配置什么 |
| --- | --- |
| 在家里连接 | 同一局域网直接配对，无需线路配置 |
| 局域网没有互联网，或短码服务不可用 | 复制邀请链接，接收端本地解析 |
| 出门用 5G 访问家里的电脑 | 在家里电脑的「设置 → 设备 → 外网访问」添加自建线路，用新邀请配对 |
| 完全不使用公共 Pair | 在发起邀请的主机设置 `CALA_PAIR_URL=`，只生成链接 |

链接携带一次性邀请和可用地址，不能让不可达的电脑变得可达。默认生成邀请时会尝试把临时邀请登记到公共 Pair，解析链接本身无需查询 Pair。使用独立的短码服务时，双方要指向同一个登记服务。

## 自建线路

在被访问电脑的桌面 App 中打开 **设置 → 设备 → 本机 → 外网访问 → 添加线路**。选择 HTTPS 时，填入已指向本机 Core 的地址。选择 Relay 时，填入中继地址和注册密钥。点「测试并保存」，通过后立即生效。失败时保留原线路。

每台电脑可同时配置一条 HTTPS 和一条 Relay。已有其中一条时，点「添加线路」会直接打开另一种的表单。两条都配置后，点击对应行即可编辑或移除。HTTPS 显示配置状态，Relay 显示实时控制连接状态。进程环境变量提供的线路在页面上只读。

线路变更会取消当前的配对码或邀请链接。已配对的设备仍保存原地址，需要重新配对才能取得新线路。切换 Wi-Fi 和蜂窝网络时，手机会从已保存的线路中自动选择。

### 手动配置

在 Core 数据目录（默认 `~/.cala`，可由 `CALA_DATA_DIR` 指定）的 `remote.env` 中填写实际使用的配置，每行一个 `NAME=value`，进程环境变量优先。只需要在被访问的电脑配置线路。配置文件只供本机使用，不提交注册密钥。

**已有 HTTPS 入口**　将支持 WebSocket 的反向代理指向 Core，默认地址为 `http://127.0.0.1:4318`。写入以下一行即可，不需要额外安装 Relay。

```dotenv
CALA_REMOTE_URL=https://mini.example.com
```

**自建 Relay**　在公网服务器[部署 cala-relay](self-hosting.md)，为每台被访问的电脑分配一个注册密钥。将以下两行写到对应电脑上。主机会主动连到中继。

```dotenv
CALA_RELAY_URL=https://relay.example.com
CALA_RELAY_HOST_KEY=换成服务器分配给这台电脑的密钥
```

两种线路可单独或同时使用。未配置时没有默认公网线路。Core 只使用提供的地址，不创建域名或启动第三方隧道程序。手动编辑文件后重启 Core，取消旧邀请再生成新邀请。

升级时，将旧配置中的中继地址和密钥放在同一个 `remote.env` 中。如果以前只配置了密钥，需补全地址。原先自动分配的隧道不再由 Core 维护。

## 设备与权限

- iPhone 已配对后，打开「设置 → 高级 → 连接电脑」可继续扫码、输入配对码或粘贴链接。电脑之间无需互相配对。每台电脑单独授权，已有的 Mesh 路径会和直连按电脑身份合并。重复连接已手动配对的电脑会沿用现有授权。
- 电脑和 iPhone 上的 Cala Bot 都按时间汇总当前设备有权读取的聊天记录。同一台电脑经直连和 Mesh 只读取一次。切换项目或更换接收消息的电脑，已有记录仍然可见。
- iPhone 首次连接时会自动选定一台电脑，在「设置 → Cala Bot」可以切换。手机把新消息、回复、已读标记和其他 Bot 写入都交给选定电脑。直连中断时可经 Mesh 访问同一台电脑。它离线时，手机仍可读取其他电脑的记录，写入需等它恢复或手动切换。
- 例如手机选了 A，A 已连接 B，C 只与手机配对。手机能看到三台电脑的对话。新消息由 A 处理，回复 B 的对话由 A 转发给 B。要回复 C 的对话，需切换到 C，或让 A 获得访问 C 的权限。
- 手机和电脑都按设备 ID 选路，配对顺序不影响优先级。直连 A 失败时，如果 B 有权访问 A，就经 B 访问 A。直连恢复后，下次刷新会切回直连。任务始终在 A 上执行。若 A 已关机，B 仍可独立使用。
- 已加入 Cala Mesh 的 iPhone 打开「设置 → 高级 → 邀请新设备」。默认使用 Cala Mesh，也可以切换到单向操控。手机自动选择可直连的在线电脑，弹窗标题显示本次邀请的电脑。单向配对的手机只能邀请其他设备单向操控这台电脑。
- 已配对的电脑打开「设置 → 设备」，选择在线的远端电脑后点「邀请新设备」。代其他电脑邀请只提供单向操控。弹窗标题标明目标电脑。新设备单独领取自己的凭据，之后无需发起邀请的手机或电脑在线。
- 邀请权限跟随直接配对的 Mesh 控制端。用 Mesh 码直接配对的浏览器与 iPhone 权限相同。单向配对的设备不能查看、替换或取消有效的 Mesh 码。
- 同一主机同时只显示一个有效码。重新打开弹窗会沿用当前码和对应模式。关闭窗口可重新查看，取消配对会让所有设备上的当前码失效。成功后可点「继续邀请」。
- 在电脑「设置 → 设备 → 配对码」选择 **Cala Mesh**（默认）或 **单向操控**。点 ⓘ 可查看控制方向动图和 Cala Bot 历史的共享范围。切换模式会让原码失效，已有配对保持原权限。
- 另一台电脑打开「设置 → 设备 → 添加设备」，输入或粘贴 8 位配对码。核对电脑名称、箭头方向和共享范围，再点「配对并互相操控」或「连接」。若只建立了一个方向，界面会提示结果。单向模式下，输码的设备可以操控显示配对码的电脑。
- SSH：添加设备 → 通过 SSH 连接 → 输入 SSH 别名或 `user@host` → 打开项目。
- 首次启动只配置本机。进入工作区后，从设置 → 设备添加远程电脑。
- 配对码 5 分钟内有效。iPhone 点「连接电脑」后可扫码、输入或粘贴 8 位码，识别成功后自动连接。手机只作为控制端。选用 Cala Mesh 后，手机可以访问已授权的其他电脑。
- 连接完成后可以选择当前 Space 中的远程项目，或输入远程目录创建项目。

原始邀请 API 保留，兼容已有客户端。

## 短码服务

Core 和 iOS 从同一份 [Pair 入口列表](../assets/shared/pair-urls.txt)打包默认地址。可以在构建时替换该列表，也可在运行时用 `CALA_PAIR_URL` 覆盖。短码服务只保存临时邀请。配对后由设备直接建立业务连接，公共 Pair 不提供转发。

自建短码服务可直接运行 [cala-pair](self-hosting.md)。公共 Pair 使用 [Worker](../infra/cloudflare/wrangler.jsonc) 和 [Nginx](../infra/cloudflare/cala-pair.nginx.conf)，两个入口共享同一份临时记录。自建公网线路无需部署短码服务。

## 生命周期

1. Core 创建一次性邀请。启用短码时，尝试将临时邀请和设备名登记到 Cala Pair。仅在未获得短码时，Core 将邀请编码为链接。
2. Pair 使用密码学随机数分配 8 位数字码，保留前导零；登记请求可按 owner 重试。
3. 电脑输完短码会预览邀请。确认后，本机 Core 再次从 Pair 取回邀请，核对主机与模式。加入 Cala Mesh 时，本机还会附带仅用于对方回连的一次性邀请。iOS 直接兑换短码，无需回连。
4. 目标 Core 在 SQLite 事务中一次性消费邀请，签发设备凭证。Pair 不保存设备长期凭证。
5. 查询本身不消耗短码，目标暂时离线时可以重试。成功后原始邀请已不可再次消费。
6. 取消时立即删除 Core 的授权邀请，并尝试删除 Pair 记录。Pair 记录最多有效 5 分钟，服务定期清理过期记录。每个客户端 IP 每分钟最多 30 次注册/解析/删除请求。

目标点击允许连接时，如果未配置地址，Core 自动启用实际默认网卡上的 LAN 监听并保存该选择；普通启动仍默认仅监听 loopback。重启会恢复已启用的 LAN 访问。现有远程地址、Relay 配置会继续进入邀请。短码发现不替代网络传输：跨公网连接仍需要可用 Relay/Tunnel 或 SSH。

## 接口与配置

| 接口 | 用途 |
| --- | --- |
| Pair `POST /v1/pair/codes` | 注册临时邀请，返回短码和过期时间 |
| Pair `POST /v1/pair/resolve` | 解析短码 |
| Pair `DELETE /v1/pair/codes` | 用 owner 撤销记录 |
| Pair `GET /v1/pair/health` | 可达性探测 |
| Core `GET/POST/DELETE /v1/pairing/code` | 查询、生成、取消目标主机的短码或备用链接。仅本机和直接配对的 Mesh 控制端可以管理 Mesh 邀请，GET 返回 `can_mesh` |
| Core `POST /v1/peers/code/preview` | 核对目标电脑、设备类型和控制方向，需管理凭证，不消耗短码 |
| Core `POST /v1/peers/code` | 以短码或链接连接另一个 Core；需管理凭证 |
| Core `POST /v1/pairing/code/claim` | 浏览器兑换当前页面所属 Core 的短码或链接；不能配对第三方主机 |

- `CALA_PAIR_URL`：覆盖 Pair 入口，用于自托管或本地测试。
- `CALA_DEVICE_NAME`：覆盖 Pair 显示的电脑名；默认使用系统主机名。
- `CALA_SSH_RELEASE_BASE_URL`：覆盖 SSH 下载源；默认 `https://github.com/kafkalm/cala/releases/download`。仍按版本和平台选择二进制并验证 SHA256。

Web 与桌面共用页面和 API。管理其他 Core 的操作仍需要宿主管理凭证，普通浏览器配对凭证不获得跨主机管理权限。iOS 通过 Cala Pair 解析 8 位码，使用邀请中的局域网、HTTPS 或 Relay 地址连接目标主机。调试时可用 `CALA_PAIR_URL` 指向同一个本地 Pair。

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
cargo build --locked --bins
cargo test --locked --workspace
node --test infra/cloudflare/worker.test.mjs
python3 scripts/smoke_pair_link.py
python3 scripts/smoke_relay.py
python3 scripts/smoke_remote_routes.py
# 需要临时 Python 环境安装 asyncssh：
python scripts/smoke_ssh.py
```

短码验收需要在另一个终端运行 `target/debug/cala-pair`。验证 Worker 时改用 `npx wrangler dev --local --config infra/cloudflare/wrangler.jsonc --port 8799`。两项测试各用一份新额度，重启 Rust Pair 或等待一分钟后再运行下一项。

```sh
node scripts/smoke_pair.mjs
node scripts/smoke_remote_ui.cjs
```

[桌面邀请](design/proposals/remote-by-default/pair-invite.png) · [控制方向动图](design/proposals/remote-by-default/pair-info.gif) · [互控确认](design/proposals/remote-by-default/pair-confirm.png) · [iPhone 邀请](design/proposals/remote-by-default/pair-ios.png) · [iPhone 首次配对说明](design/proposals/remote-by-default/pair-info-ios.png) · [SSH](design/proposals/remote-flow/implemented-web-ssh.png) · [打开项目](design/proposals/remote-flow/implemented-web-projects.png)
