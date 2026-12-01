-- Exclude streaming text and tool output from board reads. The predicate below
-- is shared with the view so SQLite can use the partial index on old events too.
CREATE INDEX IF NOT EXISTS card_events_by_task ON events(task_id,id)
WHERE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered','request.expired','completed','failed','interrupted')
   OR (kind='provider' AND json_extract(payload,'$.method') IN ('thread/tokenUsage/updated','turn/completed'));

CREATE VIEW IF NOT EXISTS card_events AS
SELECT task_id,id,CAST(round(unixepoch(created_at,'subsec')*1000) AS INTEGER) AS at,
  CASE WHEN kind='provider' THEN json_extract(payload,'$.method') ELSE kind END AS event,
  CASE kind WHEN 'turn.started' THEN json_object('thread',json_extract(payload,'$.thread_id'),'turn',json_extract(payload,'$.turn_id'))
    WHEN 'request.pending' THEN json_object('id',json_extract(payload,'$.id'),'blocking',coalesce(json_extract(payload,'$.params.isBlocking'),1))
    WHEN 'request.answered' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'request.expired' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'provider' THEN json_object('thread',json_extract(payload,'$.params.threadId'),
        'turn',coalesce(json_extract(payload,'$.params.turn.id'),json_extract(payload,'$.params.turnId')),
        'total',json_extract(payload,'$.params.tokenUsage.total'),
        'usage',json_extract(payload,'$.params.turn.error.usage'),
        'claude',json_extract(payload,'$.params.turn.error.type'),
        'stopReason',json_extract(payload,'$.params.turn.error.stopReason'))
    ELSE '{}' END AS data
FROM events
WHERE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered','request.expired','completed','failed','interrupted')
   OR (kind='provider' AND json_extract(payload,'$.method') IN ('thread/tokenUsage/updated','turn/completed'));
