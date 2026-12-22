# 自建 Cala Pair 和 Cala Relay

| 想实现的功能 | 部署 | 默认监听地址 |
| --- | --- | --- |
| 自己管理 8 位短码 | [cala-pair](../crates/cala-pair/src/main.rs) | `127.0.0.1:8799` |
| 让外网设备连接没有公网地址的电脑 | [cala-relay](../crates/cala-relay/src/main.rs) | `127.0.0.1:4320` |

两个服务都能单独编译和运行，无需 Cala Account、Node.js 或数据库。可以只替换其中之一。托管线路使用可选的[短期租约协议](cloud-relay.md)。

```text
首次配对    主机 Core ── 登记邀请 → Pair ← 查询短码 ── 访问端
远程访问    主机 Core ←─────────→ Relay ←─────────→ 访问端
                      └───── 两端之间的 TLS ─────┘
```

## 启动服务

在仓库根目录使用稳定版 Rust。按需选择包，分别启动进程。下文的 `HOST_KEY` 指在部署环境保存的主机密钥。每台主机用 `openssl rand -hex 32` 生成一次，主机和中继使用同一个值，重启时沿用。

```sh
cargo build --release --locked -p cala-pair
target/release/cala-pair
```

```sh
cargo build --release --locked -p cala-relay
CALA_RELAY_HOST_KEYS="$HOST_KEY" target/release/cala-relay
```

可用 `CALA_PAIR_LISTEN` 和 `CALA_RELAY_LISTEN` 修改监听地址。公网部署时使用 HTTPS 入口。两个服务可以共用域名。

| 入口路径 | 转发到 | 用途 |
| --- | --- | --- |
| `/v1/pair/*` | Pair | 登记、解析、取消、健康检查。禁用缓存和请求体日志 |
| `/control` | Relay | 主机以注册密钥建立控制连接 |
| `/attach/{id}` | Relay | 主机用相同密钥接入待连接的数据通道 |
| `/dial/{route}` | Relay | 访问端请求连接指定主机 |

Relay 入口透传 WebSocket Upgrade 和 Authorization。多台主机的密钥用逗号分隔。访问端从 v2 邀请获得路由和主机证书。它在通道内验证主机，目标 Core 决定是否授权设备。中继仍能看到 IP、路由、连接时间和流量大小。

Pair 每个 IP 每分钟最多 30 次登记、解析和取消请求。默认按 TCP 对端记数。反向代理后要区分访客时，在 Pair 上设置 `PAIR_PROXY_SECRET`，让代理用同一密钥覆盖 `X-Pair-Proxy`，并用客户端 IP 覆盖 `X-Pair-Client`。健康检查 `GET /v1/pair/health` 不占额度。

## 连接设备

**自建 Relay**　在被访问电脑打开「设置 → 设备 → 本机 → 外网访问 → 添加线路」，选择 Relay，填入中继地址和这台电脑的注册密钥。点「测试并保存」立即生效。访问端无需注册密钥。

**自建 Pair**　将两端的 `CALA_PAIR_URL` 指向同一服务。iOS 可在 Xcode 的 Run 环境变量中指定，或在构建前修改 [Pair 入口列表](../assets/shared/pair-urls.txt)。若只用邀请链接，在主机设置 `CALA_PAIR_URL=` 即可跳过短码登记。未设置时默认尝试公共 Pair，登记失败也会提供链接。

**手动配置**　在 Core 数据目录的 `remote.env` 中按需填写并重启 Core。只自建 Pair 时填第一行，只自建 Relay 时填后两行。进程环境变量优先，受环境变量管理的线路在界面中只读。

```dotenv
CALA_PAIR_URL=https://remote.example.org
CALA_RELAY_URL=https://remote.example.org
CALA_RELAY_HOST_KEY=换成这台电脑的注册密钥
```

在主机「设置 → 设备」生成新邀请，按[配对流程](remote-pairing.md)连接。在界面更改线路会取消当前邀请。已配对设备保存了原来的中继地址、路由和主机证书，迁移时保留这三项可免去重新配对。

**Pair 的存储范围。** 短码最多有效 5 分钟，服务能读取原始邀请及其中的一次性凭据。解析不会消费邀请，目标 Core 在授权时消费它。Rust 版把临时记录放在单进程内存中，每分钟清理，重启会清空未过期的短码。此时在主机取消旧码并重新生成即可。已有配对不受影响。

同一组短码入口应指向同一个注册表。Rust 服务和 [Cloudflare Worker](../infra/cloudflare/pair.mjs) 使用相同的短码接口，各自持有独立记录。切换后要让两端使用相同入口。

## Linux 镜像与验证

[打包工作流](../.github/workflows/remote-services.yml)按服务分别构建 Linux amd64 静态文件和镜像，检查启动及接口，保存带提交号的构建产物。下载并解压对应的 Actions 产物后执行 `sha256sum -c SHA256SUMS`，再用 `docker load -i cala-pair.tar.gz` 或 `docker load -i cala-relay.tar.gz` 导入。工作流不会推送镜像或更新线上服务。

本地从源码构建镜像时，把 `service` 设成所需的包名。

```sh
service=cala-pair
rustup target add x86_64-unknown-linux-musl
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --locked --target x86_64-unknown-linux-musl -p "$service"
docker build --platform linux/amd64 --target "$service" -t "$service" \
  -f infra/services.Dockerfile target/x86_64-unknown-linux-musl/release
```

镜像以非 root 用户运行，在容器内监听所有接口。反向代理部署在宿主机时，仅映射到回环地址。下面使用本地构建的镜像名。从 Actions 导入时，使用 `docker load` 输出的带提交号的镜像名。

```sh
docker run -d -p 127.0.0.1:8799:8799 cala-pair
docker run -d -p 127.0.0.1:4320:4320 -e CALA_RELAY_HOST_KEYS="$HOST_KEY" cala-relay
```

开发回归使用临时 Core。短码测试会耗尽该测试 IP 当分钟的额度，请使用全新的本地 Pair 实例。Relay 测试会自行启动临时中继。

```sh
cargo build --locked --bins
# 在一个终端运行
target/debug/cala-pair
# 在另一个终端运行
node scripts/smoke_pair.mjs
python3 scripts/smoke_relay.py
```
