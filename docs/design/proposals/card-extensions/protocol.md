# Card Extension v1 · 开发者协议

[卡片设计](README.md) · [来源扩展和 GitHub 示例](sources.md)

**核心接口是 `resolve(targets) → results`。** 每个目标可以返回多条有稳定标识的内容，或返回空列表。URL、Git、外部服务和第三方 SDK 都是可选的。

## 一个不需要链接的扩展

下面的扩展为每个 Topic 计算用量占预算的比例。示例预算为 10 万 Token。它只读 Core 已有的累计用量，不需要外部账户。

### 1. 声明输入

在任意目录中放两个文件，或直接选择[示例目录](example.budget/)。该示例依赖执行机已安装的 Node.js。第一个是 `extension.json`。

```json
{
  "api_version": 1,
  "id": "example.budget",
  "name": "用量预算",
  "version": "1.0.0",
  "preview": [{"label":"用量预算","text":"已用 72%"}],
  "input": "topic",
  "zone": "footer",
  "fields": ["usage"],
  "command": ["node", "resolve.mjs"]
}
```

| 声明 | Core 提供什么 |
| --- | --- |
| `id` | 使用英文字母、数字、点、下划线或连字符。内置扩展 ID、`.`、`..` 和旧版保留的 `progress` 不可用 |
| `author`、`version` | 可选的作者与版本字符串，显示在安装窗口 |
| `preview` | 可选的样例数组，每项为 `label`、`text` 与可选 `compact`、`tone`、`link`。将 `link` 设为 true 显示外链图标。预览只排版，不能打开链接，也不执行程序。没有样例和实际结果时回退到声明字段或域名 |
| `input: "topic"` | 对项目中的 Topic 按需提供所选字段。没有关联来源的 Topic 同样参与 |
| `fields` | 首版可选 `topic_id`、`status`、`git`、`usage`、`timing`。来自 [Topic 快照](../../../api.md#topic-and-task-cards-in-snapshots)。未声明字段不传，已声明但暂时不可用的字段为 null |
| `input: "source"` | 可选的[来源专用模式](sources.md)。按 `origins` 匹配已有来源，一次处理一批 URL，给原条目补充状态。只在此模式要求域名 |
| `zone` | Topic 扩展默认位置，可选 `below_title`（标题下方，缺省值）或 `footer`（卡片底部）。用户可以按项目覆盖。来源模式跟随「关联来源」，顶部保留给任务进度 |
| `refresh_seconds` | 需要查询外部变化时指定刷新间隔，例如 300。省略则仅在输入或配置变化、手动刷新时执行。临时错误仍可退避重试 |

每批只包含同一项目的目标，超时为 30 秒。`project_id` 用于查找扩展自己维护的项目配置。`id` 是临时回传标识，不能当作 Topic ID。需要按 Topic 查询排期时显式请求 `topic_id`。

### 2. 读取 stdin，写入 stdout

Core 每批启动一次程序，写入一个 UTF-8 JSON 对象后关闭 stdin。上限 20 个目标。将下面输入保存为 `request.json`。

```json
{
  "api_version": 1,
  "project_id": "project-1",
  "targets": [
    {"id":"a","usage":{"total_tokens":72000,"complete":true}},
    {"id":"b","usage":null}
  ]
}
```

第二个文件 `resolve.mjs` 如下。

```js
import { readFileSync } from 'node:fs'

const { targets } = JSON.parse(readFileSync(0, 'utf8'))
const budget = 100000
const results = targets.map(({ id, usage }) => {
  if (usage?.total_tokens == null) return { id, items: [] }
  const percent = Math.floor(usage.total_tokens * 100 / budget)
  const text = (usage.complete ? '已用 ' : '已记录 ') + percent + '%'
  return { id, items: [{
    key: 'budget', label: '用量预算', text,
    tone: percent >= 100 ? 'warning' : 'neutral',
    detail: usage.total_tokens + ' / ' + budget + ' tokens'
  }] }
})
console.log(JSON.stringify({ results }))
```

运行 `node resolve.mjs < request.json`，结果应为下方内容。此示例可脱离 Cala 调试。零用量显示 0%，缺数据则不占位置。

```json
{
  "results": [
    {"id":"a","items":[{"key":"budget","label":"用量预算","text":"已用 72%","tone":"neutral","detail":"72000 / 100000 tokens"}]},
    {"id":"b","items":[]}
  ]
}
```

## 同一个扩展返回多项

例如测试扩展声明 `fields: ["git"]` 和 `refresh_seconds: 300`。按项目配置找到对应仓库，用 [git.oid](../../../../crates/cala-core/src/worktree/integration.rs) 精确查询该提交的测试报告。没有可核实的提交时返回空列表。若工作区另有未提交修改，详情标明结果对应的提交，不能宣称已覆盖这些修改。

```json
{
  "results": [{
    "id": "c",
    "items": [
      {"key":"tests","label":"自动化测试","text":"2 项失败","compact":"2 项测试失败","tone":"danger","detail":"PDF 导出 · 126 / 128 通过"},
      {"key":"coverage","label":"覆盖率","text":"92.4%"},
      {"key":"artifact","label":"构建产物","text":"Cala.dmg","url":"https://builds.example.org/284/Cala.dmg"}
    ]
  }]
}
```

| 字段 | 语义 |
| --- | --- |
| `key` | 目标内唯一的稳定键，用于更新和焦点恢复。不能拿数组位置、每次运行 ID 或当前数值当键 |
| `label`、`text` | 名称和值。默认并排显示，均为纯文本。来源项沿用原始跳转身份 |
| `compact` | 可选的卡片短文案，详情保留完整名称和值。空间不够时仍由 Cala 决定截断 |
| `tone` | 可选，默认 `neutral`。还支持 `positive`、`info`、`warning`、`danger`。后两项参与隐藏异常提示 |
| `detail`、`url` | 可选的一行详情和 HTTP(S) 跳转地址。没有 URL 就不画外链箭头。登录密钥不进入链接或文案 |

每个请求目标对应一个结果。顺序不限，按 `id` 匹配。成功时 `items` **完整替换这个目标上一次的结果**，空数组表示当前无内容，下一轮仍可重新出现。`skip: true` 表示此输入不支持，输入或配置变化前不再查询。日志写 stderr，stdout 仅输出单个 JSON 对象，成功退出码为 0。

查询失败用 `{"id":"c","error":"temporary"}`。可选 `auth`、`unavailable`、`temporary`、`rate_limited`，限流可附同级 `retry_after_s`。保留同一输入的旧值并标记过期。测试失败属于成功读到的业务结果，返回 `items`。错误项不清除其他目标或其他扩展的数据。

## 安装与运行

在执行设备打开「设置 → 通用 → 卡片扩展 → 安装扩展」。预览后确认安装，再在全局或自定义项目里启用并保存。安装后默认关闭，同 ID 不覆盖。安装位置为 `$CALA_DATA_DIR/card-extensions/<id>`，桌面端默认数据目录为 `~/.cala`。

| 入口 | 行为 |
| --- | --- |
| GitHub | 输入 `owner/repository` 或 HTTPS 仓库地址。支持公开仓库。优先选最新发布中的 `cala-extension-<os>-<arch>.zip`（例如 `cala-extension-macos-aarch64.zip`），再选 `cala-extension.zip` 或唯一无平台标记的 ZIP。无 ZIP 资产时检查该版本源码，无发布时检查默认分支。源码需可直接运行 |
| ZIP 文件 | 选择本机 ZIP。顶层或唯一一层目录中包含 `extension.json` 和运行文件。支持 Store、Deflate，不接受符号链接。GitHub 下载最多 128 MiB，解包最多 256 MiB |
| 本地目录 | 选择包含 `extension.json` 的目录。安装时创建目录符号链接，保留原文件。修改程序后，下次执行使用新文件。需要立即刷新缓存时关闭并保存，再开启并保存 |

Core 按清单的参数数组启动程序，工作目录为该扩展目录。不运行构建脚本或安装依赖。开发者可以在示例目录中运行 `zip cala-extension.zip extension.json resolve.mjs`，再将产物作为 GitHub Release 附件发布。

- **信任**　仅安装可信程序。字段选择限制协议传输，本机进程没有沙箱。Core 保留主目录、PATH 等基础环境，由扩展自行读取登录配置。工作区的配对设备能看到结果。
- **调度**　项目看板读取时触发后台计算，每个项目内同一扩展同时运行一批。静态输入相同时合并。声明耗时或用量后按 Topic 采样，变化时通常间隔至少 10 秒，采样期间保留上次结果。声明的提交或状态变化会切换输入。归档的 Topic 不再调度。
- **一致性**　区域、排序和开关按项目存入 SQLite。程序结果与重试时间在执行机内存中，重启后重新计算。来源条目沿用来源组键。保存排序不重置已启用的程序。
- **故障**　无效 JSON、超时或异常退出只影响该批。缺失、重复或格式错误的结果只影响对应目标。限流遵守恢复时间，授权失败等登录后手动重试。
- **分发**　[快照](../../../../crates/cala-core/src/queries/board.rs) 不等待外部进程。来源和外部程序按扩展各提供前三项、总数和异常数。客户端从现有 Topic 和 Task 数据计算其他内置项，统一按项目顺序展示。两区独立展开，共用同一版本的详情请求，在各自区域内筛选和分段渲染。旧版 Core 的来源也在原位置展开。

[Core 接口](../../../api.md#card-extensions) · [调度实现](../../../../crates/cala-core/src/card_extensions/runner.rs) · [卡片实现](../../../../desktop/src/features/topics/CardExtensions.tsx)
