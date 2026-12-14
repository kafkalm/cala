CREATE TABLE IF NOT EXISTS races (
 id TEXT PRIMARY KEY, topic TEXT NOT NULL REFERENCES topics(id),
 kind TEXT NOT NULL CHECK (kind IN ('individual','team','worker')),
 commander TEXT REFERENCES orchestration_roots(task_id),
 base TEXT NOT NULL, source TEXT, decision TEXT,
 automatic INTEGER NOT NULL DEFAULT 0, request_id TEXT,
 UNIQUE(commander, request_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS open_race ON races(topic,ifnull(commander,'')) WHERE decision IS NULL;
CREATE TABLE IF NOT EXISTS racers (
 race TEXT NOT NULL REFERENCES races(id), task TEXT PRIMARY KEY REFERENCES tasks(id),
 tree TEXT UNIQUE NOT NULL
);
CREATE INDEX IF NOT EXISTS racers_by_race ON racers(race);
CREATE VIEW IF NOT EXISTS race_tasks AS
 SELECT t.id, t.status, t.topic_id, e.worktree, x.race, x.task AS root, r.decision, r.kind
 FROM tasks t JOIN task_execution e ON e.task_id=t.id
 JOIN racers x ON x.tree=e.worktree JOIN races r ON r.id=x.race;
CREATE VIEW IF NOT EXISTS inactive_racers AS
 SELECT id FROM race_tasks WHERE decision IS NOT NULL AND (kind='worker' OR root<>decision);
DROP VIEW IF EXISTS topic_states;
CREATE VIEW topic_states AS
SELECT o.id, o.archived_at, CASE
 WHEN o.archived_at IS NOT NULL THEN 'archived'
 WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status IN ('waiting_for_approval','needs_input','interrupted','failed') AND NOT EXISTS(SELECT 1 FROM inactive_racers i WHERE i.id=t.id)) THEN 'needs_you'
 WHEN EXISTS (SELECT 1 FROM races r WHERE r.topic=o.id AND r.decision IS NULL AND NOT EXISTS(
  SELECT 1 FROM race_tasks rt WHERE rt.race=r.id AND rt.status IN ('running','queued','waiting_for_approval','needs_input')
 )) THEN 'needs_you'
 WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id)
 AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status<>'completed' AND NOT EXISTS(SELECT 1 FROM inactive_racers i WHERE i.id=t.id)) THEN 'done'
 ELSE 'working' END AS status FROM topics o;
