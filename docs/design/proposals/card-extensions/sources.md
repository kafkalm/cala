# 内置扩展 · 关联来源

[卡片设计](README.md) · [通用协议](protocol.md)

每个关联目标贡献一项。即使没有安装任何第三方程序，Cala 也保留现有来源行、跳转、引文和管理操作。GitHub PR 和 Issue 的状态由「关联来源」直接补齐，无需安装或单独开启。下图展示只有来源项的卡片。

![桌面两张 Topic 卡片与手机关联来源面板](card.png)

图中第一张卡片同时回答了两个问题。Codex 已完成修改，PR #284 的检查仍然失败。点编号直接打开 PR，点 `+2` 在 Cala 里看另外两条关联。

## 一张卡片怎么用

| 场景 | 用户操作 | 卡片反馈 |
| --- | --- | --- |
| Radar 从 Issue 创建 Topic | 0 次 | 自动匹配已启用的扩展，23 条评论只查一个 Issue |
| 给普通 Topic 关联 PR | `⋯ → 关联来源`，粘贴 URL，回车 | 空列表直接聚焦输入框。链接保存后立即可打开，状态随后补齐 |
| Agent 创建了 PR | 创建工具拿到 URL 后调用现有的 [添加来源接口](../../../api.md#topic-sources) | 和手工关联走同一路径。没有提交链接的工具仍需手动关联 |
| Issue 发起，后续主要关心 PR | 点 `+N`，点 PR 行的图钉 | PR 固定显示在卡上，原 Issue 和评论不动。再点取消 |
| 20 个来源 | 点 `+19`，输入 `OPS-29`，点结果 | 跨页查找并打开工单。也可以直接在结果行改固定项 |

**关联由人或创建工具确认。** 不扫描聊天文本，不从分支名猜工单。已有自动来源继续由 Radar 管理。没有来源就省略来源项，任意普通 URL 在没有扩展时仍能打开。

## 哪一条出现在卡上

- 沿用标题下、Task 上方的[来源行](../topic-sources/refinement-v2.md)。默认仍显示最早的主来源，手动固定优先。状态变化不切换目标。固定目标被移除后恢复默认。折叠时来源随任务收起。
- 点带 ↗ 的摘要直接跳转，点右侧箭头或 `+N` 查看全部。只有来源时，N 是其余来源目标数。混合展示时按[卡片规则](README.md)计算。
- 在扩展详情中搜索编号、名称、域名和状态，或筛选异常。点「关联来源」管理链接及查看证据。Session 保留原来的来源入口。
- 查询期间保留原链接。读取失败后显示上次结果和时钟，详情可重试。停用来源提供方后恢复原标签。关闭内置关联来源时，相关程序也暂停查询。

![无关联、手动添加、首次读取和大量来源下的刷新失败](states.png)

图为概念稿。GitHub.com 已内置，GitLab、Linear、Jira 的状态仍需对应的社区扩展。

执行机优先使用 `GH_TOKEN`、`GITHUB_TOKEN`，也会复用已登录的 GitHub CLI。认证后按批查询 PR 的检查与评审结果，私有仓库需要相应读取权限。未登录时通过公开接口查询开放、关闭、合并和草稿状态。同一项目内按不同目标各请求一次，多个卡片引用同一目标共享缓存。大量不同目标建议登录后使用批量查询。看板读取时按项目复用结果，五分钟后再次读取会触发后台刷新。遇到限流保留链接与已有状态，到期后自动重试。

| 同一套接口 | 卡片示例 | 详情示例 |
| --- | --- | --- |
| GitHub PR | PR #284 · 检查失败 | kafkalm/cala · 修复导出 |
| GitHub Issue | Issue #261 · 开放中 | cala · 导出字体缺失 |
| GitLab MR | MR !76 · 需修改 | mobile/client · 2 条未解决讨论 |
| Linear | CAL-87 · 进行中 | Desktop · 修复 PDF 导出 |
| Jira | OPS-29 · 等待发布 | Platform · 周四发布窗口 |

**一个 PR 同时有多种状态时**，内置 GitHub 解析器优先给出最有用的一条。先看已合并或已关闭，仍开放时依次看检查失败、需修改、草稿、检查中、评审结果。详情显示仓库和标题。缺少检查数据时只显示已知状态，不推断检查通过。这个顺序只适用于 GitHub，Jira 可以直接返回团队自己的工作流名称。

## 给已有来源补状态

在通用协议中声明 `input: "source"` 和 `origins`。每个目标只传去掉查询串与锚点的 URL。原网址留给 Cala 跳转。靠查询串区分对象的站点暂不支持。同一项目的同一 origin 只选一个来源状态提供方，按协议、域名和端口精确匹配。自托管站点由安装者填写实际 origin。此约束仅用于给同一来源补状态，其他扩展可以自由查询同一平台。

以下是可选的自定义示例。项目启用声明了 `https://github.com` 的社区提供方时，它接管该站点，内置查询暂停。停用后恢复内置查询。

### 1. 声明站点

在执行机的 `<Cala 数据目录>/card-extensions/example.github/` 放两个文件。清单 `extension.json` 如下。

```json
{
  "api_version": 1,
  "id": "example.github",
  "name": "GitHub",
  "preview": [{"label":"PR #284","text":"开放中","link":true}],
  "input": "source",
  "refresh_seconds": 300,
  "origins": ["https://github.com"],
  "command": ["node", "resolve.mjs"]
}
```

### 2. 读写一份 JSON

Core 每批启动一次程序，向 stdin 写入一个 UTF-8 JSON 对象后关闭输入。最多 20 个目标。`id` 是批内临时标识，按原值回传。

```json
{
  "api_version": 1,
  "project_id": "project-1",
  "targets": [
    {"id":"a","url":"https://github.com/kafkalm/cala/pull/284"},
    {"id":"b","url":"https://github.com/kafkalm/cala/issues/261"},
    {"id":"c","url":"https://github.com/kafkalm/cala/wiki"},
    {"id":"d","url":"https://github.com/kafkalm/private/issues/1"}
  ]
}
```

程序在 stdout 写出一个 JSON 对象并以 0 退出。结果顺序任意，日志只写 stderr。

```json
{
  "results": [
    {"id":"a","items":[{"key":"source","label":"PR #284","text":"检查失败","tone":"danger","detail":"kafkalm/cala · 1 项检查失败"}]},
    {"id":"b","items":[{"key":"source","label":"Issue #261","text":"开放中","tone":"positive","detail":"kafkalm/cala"}]},
    {"id":"c","skip":true},
    {"id":"d","error":"auth"}
  ]
}
```

每个目标最多返回一项，由内置来源扩展合并到原条目。沿用来源组身份、图标及原网址，禁止替换跳转地址。空结果、跳过或禁用只撤下补充信息。没有匹配的提供方时保持原样。

### 3. 最小 GitHub 示例

`resolve.mjs` 只读开关和合并状态，演示如何处理混合输入。示例使用 Node 和执行机已登录的 GitHub CLI，分别调用 [gh pr view](https://cli.github.com/manual/gh_pr_view) 与 [gh issue view](https://cli.github.com/manual/gh_issue_view)。这两个依赖仅属于这个示例。此简化示例省略了内置查询的检查和评审结果。

```js
import { readFileSync } from 'node:fs'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'

const run = promisify(execFile)
const { targets } = JSON.parse(readFileSync(0, 'utf8'))

async function resolve({ id, url }) {
  const { origin, pathname } = new URL(url)
  const match = pathname.match(/^\/([^/]+\/[^/]+)\/(pull|issues)\/(\d+)\/?$/)
  if (origin !== 'https://github.com' || !match) return { id, skip: true }
  const [, repo, kind, number] = match
  const pr = kind === 'pull'
  const ref = (pr ? 'PR #' : 'Issue #') + number
  try {
    const { stdout } = await run('gh', [pr ? 'pr' : 'issue', 'view', url, '--json', 'state'])
    const state = JSON.parse(stdout).state
    const text = { OPEN: '开放中', CLOSED: '已关闭', MERGED: '已合并' }[state]
    if (!text) return { id, error: 'unavailable' }
    const tone = state === 'CLOSED' ? 'neutral' : 'positive'
    return { id, items: [{ key: 'source', label: ref, text, tone, detail: repo }] }
  } catch {
    return { id, error: 'temporary' }
  }
}

const results = []
for (const target of targets) results.push(await resolve(target))
console.log(JSON.stringify({ results }))
```

把上面的输入保存为 `request.json`，在该目录运行 `node resolve.mjs < request.json` 即可独立调试。示例编号仅说明输入形状，联调时替换成自己可访问的链接。生产扩展应优先使用平台批量查询，区分鉴权和限流。一个批次内仍可返回部分成功。

## 来源专属逻辑

- 由 Topic 所属执行机从[来源分组](../../../../crates/cala-core/src/topic/sources.sql)获取目标，按项目、提供方、归一化 URL 共用结果。兼容今天标为 `link` 的 GitLab、Linear 和 Jira 地址。23 条评论仍是一个 Issue。删除最后一处引用才停止更新。Radar Scanner 继续负责采集新反馈，独立维护游标。
- [来源投影](../../../../crates/cala-core/src/topic/sources.rs)负责分组与原始记录。原 `source_summary.primary`、来源数量与分页证据保持原义。扩展结果、固定和刷新使用[通用接口](../../../api.md#card-extensions)。提供方只补充内容，位置由内置「关联来源」决定。
