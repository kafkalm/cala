-- Keep session ownership (task, cascading on purge) separate from a reusable
-- execution target. A missing target must never trigger first-run allocation.
ALTER TABLE bot_schedules RENAME TO schedules;
ALTER TABLE schedules ADD COLUMN owner_topic TEXT REFERENCES topics(id) ON DELETE CASCADE;
ALTER TABLE schedules ADD COLUMN execution TEXT NOT NULL DEFAULT 'continue_session';
ALTER TABLE schedules ADD COLUMN target_topic TEXT;
ALTER TABLE schedules ADD COLUMN target_task TEXT;
UPDATE schedules SET execution='legacy_bot' WHERE task IS NULL;
UPDATE schedules SET settings=json_object('space',settings->>'$.space','project',settings->>'$.project') WHERE task IS NOT NULL;
CREATE INDEX schedules_by_project ON schedules(json_extract(settings,'$.project'));
CREATE INDEX schedules_by_topic ON schedules(owner_topic);
CREATE INDEX schedules_by_target ON schedules(target_task) WHERE target_task IS NOT NULL;

-- Keep the original event identity, including after plan deletion.
ALTER TABLE schedule_turns RENAME TO schedule_runs;
ALTER TABLE schedule_runs ADD COLUMN project TEXT;
ALTER TABLE schedule_runs ADD COLUMN planned_at INTEGER;
ALTER TABLE schedule_runs ADD COLUMN trigger_kind TEXT;
ALTER TABLE schedule_runs ADD COLUMN execution TEXT NOT NULL DEFAULT 'continue_session';
ALTER TABLE schedule_runs ADD COLUMN agent TEXT;
ALTER TABLE schedule_runs ADD COLUMN model TEXT;
ALTER TABLE schedule_runs ADD COLUMN merged INTEGER;
UPDATE schedule_runs SET project=(SELECT o.project_id FROM events e
    JOIN tasks t ON t.id=e.task_id JOIN topics o ON o.id=t.topic_id WHERE e.id=start);
CREATE INDEX runs_by_project ON schedule_runs(project,start);

-- Only legacy, unbound schedules use Bot flows. Keep the compatibility
-- projection separate from how native scheduled turns are identified.
CREATE VIEW legacy_schedule_activity AS
SELECT schedule,state FROM bot_flows WHERE schedule IS NOT NULL AND state IN ('running','stopping','waiting');
