# 05　按问题找回相关记忆

[六项总览](README.md)　/　[中文测试集和前次实验](../../alma-research.md)

**[本分支实现](implementation/README.md)**　自动挑选已覆盖中文、英文与混合输入。沿用原作用域、16 条与 4,096 字节上限。

**中文、英文和混合输入共用一个排序。** 桌面侧栏或 iOS 的 Cala Bot 直接提问即可。只调整每轮带给 Bot 的已有偏好。手动搜索、记忆管理和保存方式保持原样。

| 保存的键 | 偏好正文 | 用户问 |
| --- | --- | --- |
| `ios.device` | 模拟器验收选 iPhone 16 Pro | 这次验收选哪个模拟器？ |
| `ios.device` | Use iPhone 16 Pro for simulator testing. | Which simulator for testing? |

两种问法都没提 `ios.device`。旧偏好可能排在 16 条以外。两种语言都应能靠正文里的共同词找回来。

## 改一处排序

| 位置 | 改动前 | 改动后 |
| --- | --- | --- |
| 记忆页手动搜 | 键名和正文均可搜 | 原样保留，搜索为空就显示空结果 |
| Bot 选上下文 | 问题包含完整键的优先，之后按作用域和新旧排序 | 完整键仍优先，接着按正文相关性，最后用原顺序补足 |
| 可见性和预算 | 同键项目优先于空间、空间优先于全局。最多 16 条，再按序列化条目累计 4,096 字节 | 全部保留。先排除冲突、不可见和被覆盖的旧值，再算相关性。超预算整条跳过，近期决定照旧单列 |

代码见 [Bot 组装上下文](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/bot/agent.rs#L43-L61)、[手动搜索和自动挑选共用的 SQL](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/bot/memory.rs#L136-L177)、[作用域和字节限制](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/bot/memory.rs#L183-L206)。

1. 只改自动挑选分支。在可见、同键去重的全部候选中排序，最后再取 16 条。远端或已移除的项目沿用原降级逻辑，不能借用同编号的本地项目。
2. 英文按忽略大小写的单词、标识符和数字匹配。连续汉字按相邻两字匹配，「模拟器」得到「模拟」「拟器」。同一词只计一次，少见词权重高，孤立单字、泛词不单独提权。无强匹配时沿用旧顺序。首版不做翻译或同义词推断。
3. 自动挑选在独立读连接上读取可见字段，释放锁后再算分。复用[已有读连接](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/queries/board.rs#L143-L149)。已测 1、20、10,000 条下的读取和排序，验证写入连接仍可用。暂不增加索引、向量库或在线模型。

## 实测有什么收益

| 每组 20 题 | 目标进入前 3，旧 → 实验 | 目标进入前 16，旧 → 实验 |
| --- | ---: | ---: |
| 中文，沿用原词 | 3 → 20 | 16 → 20 |
| 英文，沿用原词 | 3 → 20 | 16 → 20 |
| 中文，换说法 | 3 → 9 | 16 → 17 |
| 英文，换说法 | 3 → 5 | 16 → 16 |

本轮用主线 SQL 和 [Alma 的词匹配](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/memories/words.go#L66-L182)重跑。每种语言单独建 20 条同项目偏好，各问两遍。实验按正文匹配后以新旧顺序补足。样本刻意避开完整键，能装入原字节预算。它能验证排序方向，不能推算实际回答准确率。

**最有用的数字是前 16。** 沿用原词时两种语言各多找回 4 条。换成同义说法时英文没增加，中文只多 1 条。完全没有共词的「虚拟手机」和「模拟器」仍可能匹配不到。

**验收清单**　加入未参与设计的中英混输、完整键、相反偏好和无关问题。核对真正进入上下文的条目，检查前移了什么、挤掉了什么，再测回答。跨项目误取、冲突和已删内容复现、超预算均不可接受。手动搜索的分页、来源和冲突选项保持原样。

<details>
<summary>英文测试集，均为合成示例</summary>

| 键 | 正文 | 沿用原词 | 换说法 |
| --- | --- | --- | --- |
| `ios.device` | Use iPhone 16 Pro for simulator testing. | Which simulator for testing? | Which virtual device should I pick? |
| `git.base` | Branch production patches from stable. | Which branch for production patches? | Where do I start a hotfix? |
| `radar.source` | Check email attachments for crash reports first. | Where do I check crash reports? | Where are the failure logs? |
| `qa.account` | Use the test account for sandbox payments. | Which account handles sandbox payments? | How do I sign in for a trial purchase? |
| `design.corners` | Cards use a corner radius of twelve pixels. | What corner radius do cards use? | How rounded are the panels? |
| `cache.drop` | Clear downloadable logs from the offline cache first. | What should I clear from the offline cache? | Which files can I remove to free up space? |
| `files.path` | Save screenshots in the assets folder under docs. | Which folder for screenshots? | Where do screen captures go? |
| `usage.zone` | Usage reports follow Beijing time. | Which time zone for usage reports? | What clock should we use to tally tokens? |
| `copy.action` | Label the merge button Adopt. | What label should the merge button have? | What should the button for picking a winner say? |
| `editor.key` | Insert a new line in the editor with Shift and Return. | How do I insert a new line in the editor? | How can I break a line while coding? |
| `export.format` | Export tables using commas as separators. | Which separators for exported tables? | What goes between fields in CSV? |
| `docs.language` | Write user documentation in Simplified Chinese. | What language for user documentation? | Should help pages be in English or Chinese? |
| `input.device` | Prefer the built-in microphone for voice input. | Which microphone for voice input? | How do I choose an audio source for dictation? |
| `theme.default` | Follow the system appearance on first launch. | Which appearance on first launch? | Should a new install start in light or dark mode? |
| `notify.scope` | Send notifications only when waiting for approval. | When should we send notifications? | When is it worth interrupting me? |
| `team.size` | Run at most four parallel tasks. | How many parallel tasks can I run? | How many jobs can be in flight at once? |
| `telemetry.range` | Keep performance data for seven days. | How long should we keep performance data? | When do benchmark results expire? |
| `search.shortcut` | Open global search with Command K. | What shortcut opens global search? | How do I find things across all projects using the keyboard? |
| `test.runner` | Run unit tests locally. | Where do unit tests run? | Should the test suite run on CI or my machine? |
| `review.rule` | Check uncommitted changes before review. | What should I check before review? | How do I start a code review? |

</details>
