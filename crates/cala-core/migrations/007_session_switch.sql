CREATE TABLE IF NOT EXISTS session_switches (
    task_id TEXT NOT NULL REFERENCES tasks(id),
    request_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    model TEXT,
    prompt TEXT,
    state TEXT NOT NULL,
    PRIMARY KEY(task_id,request_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS one_pending_switch ON session_switches(task_id) WHERE state='pending';
CREATE INDEX IF NOT EXISTS session_ready_by_task ON events(task_id,id) WHERE kind='session.ready';
CREATE INDEX IF NOT EXISTS session_history_by_task ON events(task_id,id);
