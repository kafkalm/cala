CREATE TABLE IF NOT EXISTS project_radars (
  project TEXT PRIMARY KEY REFERENCES projects(id), auto_start INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS radar_sources (
  id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id), kind TEXT NOT NULL,
  target TEXT NOT NULL, account TEXT NOT NULL DEFAULT '', enabled INTEGER NOT NULL DEFAULT 1,
  since INTEGER NOT NULL DEFAULT (unixepoch()), cursor TEXT, next_poll INTEGER NOT NULL DEFAULT 0,
  error TEXT, UNIQUE(project,kind,target,account)
);
CREATE TABLE IF NOT EXISTS radar_findings (
  id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id), title TEXT NOT NULL,
  kind TEXT NOT NULL, archived INTEGER NOT NULL DEFAULT 0, auto_start INTEGER NOT NULL,
  retry_at INTEGER NOT NULL DEFAULT 0, start_error TEXT,
  topic_id TEXT UNIQUE REFERENCES topics(id), UNIQUE(project,title)
);
CREATE TABLE IF NOT EXISTS radar_evidence (
  source TEXT NOT NULL REFERENCES radar_sources(id), external_id TEXT NOT NULL,
  body TEXT NOT NULL, url TEXT, finding TEXT REFERENCES radar_findings(id),
  analyzed INTEGER NOT NULL DEFAULT 0, retry_at INTEGER NOT NULL DEFAULT 0, error TEXT,
  PRIMARY KEY(source,external_id)
);
CREATE INDEX IF NOT EXISTS radar_queue ON radar_evidence(analyzed,retry_at);
CREATE INDEX IF NOT EXISTS radar_evidence_finding ON radar_evidence(finding);
