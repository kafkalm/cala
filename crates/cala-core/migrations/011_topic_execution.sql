ALTER TABLE projects ADD COLUMN default_provider TEXT NOT NULL DEFAULT 'codex';
ALTER TABLE projects ADD COLUMN default_worktree INTEGER NOT NULL DEFAULT 0;
UPDATE projects SET default_provider = (
    SELECT s.default_provider FROM spaces s
    JOIN space_projects sp ON sp.space_id=s.id WHERE sp.project_id=projects.id
);
ALTER TABLE topics ADD COLUMN orchestrate INTEGER NOT NULL DEFAULT 0;
ALTER TABLE topics ADD COLUMN worktree INTEGER NOT NULL DEFAULT 0;
ALTER TABLE topics ADD COLUMN prompt TEXT;
ALTER TABLE topics ADD COLUMN entry_task_id TEXT REFERENCES tasks(id);
