kind='turn.started' OR (kind='agent.frame' AND CASE payload->>'$.method'
  WHEN 'claude/event' THEN payload->>'$.params.event.type'='assistant'
    OR payload->>'$.params.event.event.type' IN ('message_start','message_delta')
  WHEN 'acp/event' THEN payload->>'$.params.event.params.update._meta.antigravity.turnUsage.totalTokens' IS NOT NULL
  ELSE payload->>'$.method' IN ('thread/tokenUsage/updated','model/rerouted','turn/completed') END)
