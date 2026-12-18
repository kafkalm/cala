-- A visible conversation may contain many independent provider threads.
-- The first user/assignment item already has the flow ID. A delegated item
-- sits under the original message and can finish before its parent replies.
ALTER TABLE bot_flows ADD COLUMN parent TEXT REFERENCES bot_flows(id);
ALTER TABLE bot_flows ADD COLUMN title TEXT;
ALTER TABLE bot_flows ADD COLUMN progress TEXT;
ALTER TABLE bot_flows ADD COLUMN schedule TEXT;
CREATE INDEX bot_children ON bot_flows(parent) WHERE parent IS NOT NULL;
CREATE INDEX bot_schedule_runs ON bot_flows(schedule) WHERE schedule IS NOT NULL;
CREATE INDEX bot_in_progress ON bot_flows(state) WHERE state IN ('running','waiting','stopping');
CREATE INDEX bot_chat ON bot_items(seq) WHERE flow IS NOT NULL;

CREATE TABLE bot_schedules (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, prompt TEXT NOT NULL,
  zone TEXT NOT NULL, time TEXT NOT NULL, days TEXT NOT NULL,
  settings TEXT NOT NULL, enabled INTEGER NOT NULL,
  next_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE INDEX bot_due ON bot_schedules(next_at) WHERE enabled=1;

CREATE TABLE bot_files (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  id TEXT UNIQUE NOT NULL REFERENCES bot_items(id),
  name TEXT NOT NULL, mime TEXT NOT NULL, bytes INTEGER NOT NULL,
  series TEXT NOT NULL, version INTEGER NOT NULL, content BLOB NOT NULL,
  UNIQUE(series,version)
);
