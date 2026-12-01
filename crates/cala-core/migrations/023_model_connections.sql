CREATE TABLE model_connections (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, base_url TEXT NOT NULL
);
ALTER TABLE projects ADD COLUMN default_connection_id TEXT REFERENCES model_connections(id);
ALTER TABLE sessions ADD COLUMN connection_id TEXT REFERENCES model_connections(id);
ALTER TABLE orchestration_roots ADD COLUMN connection_id TEXT REFERENCES model_connections(id);
