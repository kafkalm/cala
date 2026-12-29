-- Only usage-bearing events, keyed by task and event ID. Exclude content
-- deltas and avoid sending assistant text or tool arguments to the reducer.
CREATE INDEX IF NOT EXISTS usage_samples_by_task ON events(task_id,id) WHERE {predicate};
CREATE VIEW IF NOT EXISTS usage_samples AS
SELECT task_id,id,kind,created_at,
  payload->>'$.method' IN ('claude/event','acp/event') AS interim,
  CASE WHEN kind='agent.frame' AND payload->>'$.method' IN ('claude/event','acp/event')
    THEN json_object('method','usage/sample','params',json_object(
      'threadId',payload->>'$.params.threadId','turnId',payload->>'$.params.turnId',
      'parent',payload->>'$.params.event.parent_tool_use_id',
      'message',coalesce(payload->>'$.params.event.message.id',payload->>'$.params.event.event.message.id'),
      'type',coalesce(payload->>'$.params.event.event.type',payload->>'$.params.event.type'),
      'usage',json(coalesce(payload->'$.params.event.message.usage',
                            payload->'$.params.event.event.message.usage',
                            payload->'$.params.event.event.usage',
                            payload->'$.params.event.params.update._meta.antigravity.turnUsage'))))
    ELSE payload END AS payload
FROM events WHERE {predicate};
