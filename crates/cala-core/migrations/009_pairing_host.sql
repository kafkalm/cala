CREATE TABLE IF NOT EXISTS pairing_host (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    host_id TEXT NOT NULL,
    local_url TEXT,
    remote_url TEXT
);
INSERT OR IGNORE INTO pairing_host(singleton, host_id) VALUES (1, lower(hex(randomblob(16))));
