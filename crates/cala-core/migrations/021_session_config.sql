ALTER TABLE sessions ADD COLUMN reviewer TEXT NOT NULL DEFAULT 'user';
ALTER TABLE sessions ADD COLUMN next_config TEXT;
ALTER TABLE sessions ADD COLUMN effective_config TEXT;
ALTER TABLE orchestration_roots ADD COLUMN reviewer TEXT NOT NULL DEFAULT 'user';
ALTER TABLE orchestration_roots ADD COLUMN account TEXT REFERENCES codex_accounts(id);
