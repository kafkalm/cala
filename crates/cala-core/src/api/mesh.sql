-- Membership is a positive grant. Upgrading a paired client grants no new rights.
CREATE TABLE mesh_invites (
  digest BLOB PRIMARY KEY REFERENCES pairing_invites(digest) ON DELETE CASCADE,
  subject TEXT
);
CREATE TABLE mesh_grants (
  device TEXT PRIMARY KEY REFERENCES paired_devices(id) ON DELETE CASCADE,
  subject TEXT NOT NULL
);
CREATE INDEX mesh_subject ON mesh_grants(subject);
CREATE TABLE mesh_revoked (subject TEXT PRIMARY KEY);
CREATE TABLE mesh_identity (singleton INTEGER PRIMARY KEY CHECK(singleton=1), id TEXT NOT NULL);
CREATE TABLE mesh_schedules (
  schedule TEXT PRIMARY KEY REFERENCES bot_schedules(id) ON DELETE CASCADE,
  device TEXT NOT NULL, subject TEXT NOT NULL
);
CREATE TABLE mesh_flows (
  flow TEXT PRIMARY KEY REFERENCES bot_flows(id) ON DELETE CASCADE,
  device TEXT NOT NULL, subject TEXT NOT NULL
);
-- A durable cursor for mutations of *old* rows. Keep only the latest change per item.
CREATE TABLE bot_changes (
  revision INTEGER PRIMARY KEY AUTOINCREMENT, item TEXT UNIQUE NOT NULL
);
CREATE TRIGGER bot_item_insert AFTER INSERT ON bot_items BEGIN
  INSERT OR REPLACE INTO bot_changes(item) VALUES(NEW.id);
END;
CREATE TRIGGER bot_item_update AFTER UPDATE ON bot_items BEGIN
  INSERT OR REPLACE INTO bot_changes(item) VALUES(NEW.id);
END;
CREATE TRIGGER bot_item_delete AFTER DELETE ON bot_items BEGIN
  INSERT OR REPLACE INTO bot_changes(item) VALUES(OLD.id);
END;
CREATE TABLE mesh_memory (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, key TEXT UNIQUE NOT NULL COLLATE NOCASE,
  heads TEXT NOT NULL, conflict INTEGER NOT NULL
);
PRAGMA user_version=14;
