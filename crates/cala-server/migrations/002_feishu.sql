CREATE TABLE IF NOT EXISTS feishu_bindings (
    project_id TEXT NOT NULL REFERENCES projects(id),
    kind TEXT NOT NULL CHECK(kind IN ('chat','base')),
    target TEXT NOT NULL,
    PRIMARY KEY(project_id,kind),
    UNIQUE(kind,target)
);
