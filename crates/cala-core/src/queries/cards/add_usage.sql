INSERT INTO token_usage_history (
    day_ms, project_id, agent, model, account, basis, turns,
    input, output, cached, total, cache_input, cache_read,
    cost_usd, reported, estimated, rate_tokens, rate_ms
) VALUES (?,?,?,?,?,?,1,?,?,?,?,?,?,?,?,?,?,?)
ON CONFLICT DO UPDATE SET
    turns = turns + 1,
    input = coalesce(input + excluded.input, input, excluded.input),
    output = coalesce(output + excluded.output, output, excluded.output),
    cached = coalesce(cached + excluded.cached, cached, excluded.cached),
    total = coalesce(total + excluded.total, total, excluded.total),
    cache_input = cache_input + excluded.cache_input,
    cache_read = cache_read + excluded.cache_read,
    cost_usd = coalesce(cost_usd + excluded.cost_usd, cost_usd, excluded.cost_usd),
    reported = reported OR excluded.reported,
    estimated = estimated OR excluded.estimated,
    rate_tokens = rate_tokens + excluded.rate_tokens,
    rate_ms = rate_ms + excluded.rate_ms
