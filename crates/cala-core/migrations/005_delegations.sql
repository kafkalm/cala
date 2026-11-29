CREATE TABLE IF NOT EXISTS orchestration_roots (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    provider TEXT NOT NULL,
    model TEXT,
    autonomy TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS task_children (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    parent_id TEXT NOT NULL REFERENCES orchestration_roots(task_id)
);
CREATE INDEX IF NOT EXISTS children_by_parent ON task_children(parent_id);
CREATE TABLE IF NOT EXISTS delegations (
    parent_id TEXT NOT NULL REFERENCES orchestration_roots(task_id),
    request_id TEXT NOT NULL,
    child_id TEXT NOT NULL REFERENCES task_children(task_id),
    instructions TEXT NOT NULL,
    rework INTEGER NOT NULL,
    state TEXT NOT NULL,
    result TEXT,
    PRIMARY KEY(parent_id, request_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS one_open_delegation ON delegations(child_id)
    WHERE state IN ('pending','running');
