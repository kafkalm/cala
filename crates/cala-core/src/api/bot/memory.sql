-- A new revision gets a new cursor. Forgetting it cannot reveal an older value.
CREATE TABLE IF NOT EXISTS bot_memory (
 revision INTEGER PRIMARY KEY AUTOINCREMENT,
 scope TEXT NOT NULL CHECK(scope IN ('global','space','project')),
 owner TEXT NOT NULL, key TEXT NOT NULL COLLATE NOCASE,
 kind TEXT NOT NULL CHECK(kind IN ('preference','fact','decision')),
 value TEXT NOT NULL, flow TEXT REFERENCES bot_flows(id),
 updated_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec')*1000 AS INTEGER)),
 UNIQUE(scope,owner,key)
);
CREATE INDEX IF NOT EXISTS bot_memory_recent ON bot_memory(scope,owner,revision);
CREATE TABLE IF NOT EXISTS bot_operations (
 id TEXT PRIMARY KEY, flow TEXT NOT NULL REFERENCES bot_flows(id),
 method TEXT NOT NULL, path TEXT NOT NULL, reason TEXT,
 at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec')*1000 AS INTEGER))
);
CREATE INDEX IF NOT EXISTS bot_operations_flow ON bot_operations(flow,at);
CREATE INDEX IF NOT EXISTS bot_answer_by_task ON bot_items(task,json_extract(data,'$.id')) WHERE kind='request.answered';
CREATE INDEX IF NOT EXISTS bot_project_decisions ON bot_items(project,seq) WHERE decision;

CREATE INDEX IF NOT EXISTS bot_client_active ON bot_flows(json_extract(settings,'$.client.id')) WHERE state='running';
