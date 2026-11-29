CREATE TABLE IF NOT EXISTS task_execution (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    model TEXT,
    worktree TEXT
);
CREATE TABLE IF NOT EXISTS orchestrations (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id),
    commander TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    worker TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    phase TEXT NOT NULL,
    dispatch INTEGER NOT NULL,
    review_prompt TEXT,
    result TEXT
);
CREATE TABLE IF NOT EXISTS project_orchestrators (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    provider TEXT NOT NULL,
    model TEXT
);
