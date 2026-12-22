# 执行机模型定价

费用按轮次开始时的价格估算。统计页和供应商用量共用 [Turn::quote](../queries/cards/billing.rs)，数据优先级和限制见 [API 文档](../../../../docs/api.md#provider-usage)。

## 增加一个价格来源

1. 如果连接的模型目录已返回每 Token 的美元价格，沿用 [Service::models](../model_providers.rs)。独立的公开价格表才需要新增解析器。
2. 在本目录添加厂商模块，实现从公开响应到 `Catalog` 的转换。键使用实际模型 ID，价格统一为每百万 Token 的美元金额。区分输入、输出、缓存读取和写入。跳过无法确定单位的条目，未识别到有效价格表时返回错误。
3. 在 [SOURCES](mod.rs) 注册厂商 ID、官方地址、解析器和模型 ID 规范化函数。原生 Agent 按模型 ID 匹配，直连 API 按适配器匹配。自定义连接只使用自己上报的价格。不同供应商的同名模型需保留厂商前缀。
4. 补充解析、计价、文档格式变更和调价边界测试。运行 `cargo test -p cala-core --bin cala-core pricing::`。

## 价格历史

[同步任务](sync.rs) 独立刷新各厂商。[SQLite 存储](store.rs) 只追加发生变化的价格。新增来源首次联网时自动建档。只有首次初始化价格库时读取内置快照。

- [legacy.json](legacy.json) 固定为引入价格历史前的 Codex 估价，用于旧会话。已有 API 连接从原来的 `model-prices/<连接 ID>` 导入最后一次缓存。
- [baseline.json](baseline.json) 是 2026-12-21 从 [OpenAI](https://developers.openai.com/api/docs/pricing.md)、[Anthropic](https://platform.claude.com/docs/en/about-claude/pricing.md) 和 [Google](https://aistudio.google.com/docs/pricing.md) 解析的离线初始价格。可在这里补充新厂商的离线数据。安装前没有价格的模型保留未知费用。
