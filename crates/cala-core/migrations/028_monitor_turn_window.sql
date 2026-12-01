CREATE INDEX IF NOT EXISTS monitor_turn_window ON events(created_at,task_id) WHERE kind='turn.started';
