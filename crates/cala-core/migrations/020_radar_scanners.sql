CREATE TABLE IF NOT EXISTS radar_scanners (
    channel TEXT PRIMARY KEY,
    concurrency INTEGER NOT NULL CHECK (concurrency BETWEEN 1 AND 65535)
);
CREATE INDEX IF NOT EXISTS radar_sources_due ON radar_sources(kind, next_poll) WHERE enabled;
