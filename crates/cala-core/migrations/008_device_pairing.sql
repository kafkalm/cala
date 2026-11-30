CREATE TABLE IF NOT EXISTS pairing_invites (
    digest BLOB PRIMARY KEY NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS paired_devices (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    token_digest BLOB UNIQUE NOT NULL,
    paired_at INTEGER NOT NULL DEFAULT (unixepoch())
);
