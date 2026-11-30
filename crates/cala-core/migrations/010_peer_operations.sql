CREATE TABLE IF NOT EXISTS peer_operations (
    id TEXT PRIMARY KEY NOT NULL,
    fingerprint BLOB NOT NULL,
    status INTEGER,
    creates_task INTEGER NOT NULL,
    result BLOB
);
