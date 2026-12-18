-- Design only. Each Core owns its own rows. Public reference = (host_id, seq).
-- Install in the next Db::open migration, in the same transaction as user_version.
CREATE TABLE activity (
    seq             INTEGER PRIMARY KEY AUTOINCREMENT,
    source_key      TEXT NOT NULL UNIQUE,
    flow_id         TEXT NOT NULL,
    parent_ref      TEXT,
    operation_id    TEXT,
    event_id        INTEGER,
    happened_ms     INTEGER NOT NULL,
    recorded_ms     INTEGER NOT NULL,
    actor           TEXT NOT NULL,
    origin          TEXT NOT NULL,
    device_id       TEXT,
    kind            TEXT NOT NULL,
    is_decision     INTEGER NOT NULL DEFAULT 0 CHECK (is_decision IN (0,1)),
    target_host     TEXT NOT NULL,
    space_id        TEXT,
    project_id      TEXT,
    topic_id        TEXT,
    task_id         TEXT,
    request_id      TEXT,
    summary         TEXT NOT NULL,
    data            TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(data))
);
CREATE INDEX activity_time ON activity(happened_ms DESC,seq DESC);
CREATE INDEX activity_decisions ON activity(happened_ms DESC,seq DESC) WHERE is_decision=1;
CREATE INDEX activity_project ON activity(target_host,project_id,happened_ms DESC,seq DESC);
CREATE INDEX activity_flow ON activity(flow_id,seq);
CREATE INDEX activity_request ON activity(target_host,task_id,request_id,seq) WHERE request_id IS NOT NULL;
CREATE INDEX activity_operation ON activity(operation_id) WHERE operation_id IS NOT NULL;

-- One accepted command can have several side effects. The executor's receipt
-- is authoritative for each dispatch. Drop transient arguments after settlement.
CREATE TABLE bot_step (
    flow_id         TEXT NOT NULL,
    step_no         INTEGER NOT NULL,
    attempt         INTEGER NOT NULL DEFAULT 1,
    operation_id    TEXT NOT NULL UNIQUE,
    target_host     TEXT NOT NULL,
    auth_scope      TEXT NOT NULL,
    action          TEXT NOT NULL,
    args            TEXT CHECK(args IS NULL OR json_valid(args)),
    state           TEXT NOT NULL CHECK(state IN
                     ('ready','sending','unknown','accepted','failed','cancelled')),
    result_ref      TEXT,
    updated_ms      INTEGER NOT NULL,
    PRIMARY KEY(flow_id,step_no,attempt)
);
CREATE INDEX bot_step_recovery ON bot_step(state,updated_ms)
    WHERE state IN ('ready','sending','unknown');

-- One-shot reminders. Each row follows one executor's activity cursor.
CREATE TABLE bot_watch (
    id              TEXT PRIMARY KEY,
    flow_id         TEXT NOT NULL,
    target_host     TEXT NOT NULL,
    target_kind     TEXT NOT NULL CHECK(target_kind IN ('topic','task')),
    target_id       TEXT NOT NULL,
    turn_ref        TEXT,
    condition       TEXT NOT NULL CHECK(condition IN ('completed','failed','needs_you')),
    after_seq       INTEGER NOT NULL,
    state           TEXT NOT NULL CHECK(state IN ('active','fired','cancelled')),
    fired_ref       TEXT,
    read_ms         INTEGER
);
CREATE UNIQUE INDEX bot_watch_once ON bot_watch(target_host,target_kind,target_id,coalesce(turn_ref,''),condition)
    WHERE state='active';
CREATE INDEX bot_watch_scan ON bot_watch(target_host,after_seq) WHERE state='active';
