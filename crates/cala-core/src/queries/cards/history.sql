ALTER TABLE pairing_host ADD COLUMN usage_zone TEXT;
ALTER TABLE sessions ADD COLUMN usage_state TEXT;

-- Empty strings group unknown dimensions together (NULLs would not conflict).
-- Rate bases are distinct because their durations measure different intervals.
CREATE TABLE token_usage_history (
    day_ms INTEGER NOT NULL,
    project_id TEXT NOT NULL,
    agent TEXT NOT NULL,
    model TEXT NOT NULL,
    account TEXT NOT NULL,
    basis TEXT NOT NULL,
    turns INTEGER NOT NULL,
    input INTEGER, output INTEGER, cached INTEGER, total INTEGER,
    cache_input INTEGER NOT NULL, cache_read INTEGER NOT NULL,
    cost_usd REAL, reported INTEGER NOT NULL, estimated INTEGER NOT NULL,
    rate_tokens INTEGER NOT NULL, rate_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, day_ms, agent, model, account, basis)
) WITHOUT ROWID;
-- One sparse index serves cards, settlement and context. Ordinary text and
-- tool deltas stay solely in the transcript. The generated flag takes no
-- space in the event row and lets every reader use exactly the same predicate.
DROP INDEX IF EXISTS monitor_turn_window;
DROP INDEX IF EXISTS card_events_by_task;
DROP VIEW IF EXISTS card_events;
ALTER TABLE events ADD COLUMN for_metrics INTEGER GENERATED ALWAYS AS (
    CASE WHEN kind='agent.frame' THEN CASE json_extract(payload,'$.method')
        WHEN 'thread/tokenUsage/updated' THEN 1
        WHEN 'turn/completed' THEN 1
        WHEN 'model/rerouted' THEN 1
        WHEN 'thread/compacted' THEN 1
        WHEN 'thread/settings/updated' THEN 1
        WHEN 'item/completed' THEN payload->>'$.params.item.type'='contextCompaction'
        WHEN 'claude/event' THEN payload->>'$.params.event.type' IN ('assistant','system')
        WHEN 'acp/event' THEN payload->>'$.params.event.params.update.sessionUpdate' IN ('usage_update','config_option_update','available_commands_update')
        ELSE 0 END
    ELSE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered',
             'request.expired','completed','failed','interrupted','session.ready',
             'session.compact.turn','session.compact.clear') END
) VIRTUAL;
CREATE INDEX metric_events_by_task ON events(task_id,id) WHERE for_metrics;
CREATE VIEW metric_events AS
SELECT id,task_id,kind,payload,created_at FROM events WHERE for_metrics;
CREATE VIEW card_events AS
SELECT task_id,id,CAST(round(unixepoch(created_at,'subsec')*1000) AS INTEGER) AS at,
  CASE WHEN kind='agent.frame' THEN json_extract(payload,'$.method') ELSE kind END AS event,
  CASE kind WHEN 'turn.started' THEN json_object('thread',json_extract(payload,'$.thread_id'),'turn',json_extract(payload,'$.turn_id'))
    WHEN 'request.pending' THEN json_object('id',json_extract(payload,'$.id'),'blocking',coalesce(json_extract(payload,'$.interaction.blocking'),1))
    WHEN 'request.answered' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'request.expired' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'agent.frame' THEN json_object('thread',json_extract(payload,'$.params.threadId'),
        'turn',coalesce(json_extract(payload,'$.params.turn.id'),json_extract(payload,'$.params.turnId')),
        'total',json_extract(payload,'$.params.tokenUsage.total'),
        'usage',json_extract(payload,'$.params.turn.error.usage'),
        'claude',json_extract(payload,'$.params.turn.error.type'),
        'stopReason',json_extract(payload,'$.params.turn.error.stopReason'))
    ELSE '{}' END AS data
FROM metric_events
WHERE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered','request.expired','completed','failed','interrupted')
   OR (kind='agent.frame' AND json_extract(payload,'$.method') IN ('thread/tokenUsage/updated','turn/completed'));

PRAGMA user_version=15;
