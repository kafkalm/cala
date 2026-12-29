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
-- Follow-ups in the adopted checkout are regular Topic tasks. Other worktrees
-- must not supply a Topic's Git status or become the target of its merge row.
CREATE VIEW IF NOT EXISTS race_checkouts AS
 SELECT x.tree, CASE
   WHEN r.decision IS NULL THEN 'candidate'
   WHEN r.kind='worker' OR r.decision<>x.task THEN 'inactive'
 END AS state
 FROM racers x JOIN races r ON r.id=x.race;
CREATE VIEW IF NOT EXISTS race_tasks AS
 SELECT t.id, t.status, t.topic_id, e.worktree, x.race, x.task AS root, r.decision, r.kind
 FROM tasks t JOIN task_execution e ON e.task_id=t.id
 JOIN racers x ON x.tree=e.worktree JOIN races r ON r.id=x.race;
CREATE VIEW IF NOT EXISTS inactive_racers AS
 SELECT e.task_id AS id FROM task_execution e JOIN race_checkouts c ON c.tree=e.worktree WHERE c.state='inactive';
DROP VIEW IF EXISTS topic_states;
DROP VIEW IF EXISTS ready_races;
CREATE VIEW ready_races AS
 SELECT r.id,r.topic,r.automatic FROM races r
 WHERE r.decision IS NULL AND NOT EXISTS(
  SELECT 1 FROM race_tasks rt WHERE rt.race=r.id AND rt.status IN ('running','queued','waiting_for_approval','needs_input')
 ) AND NOT EXISTS(
  SELECT 1 FROM races child JOIN racers x ON x.task=child.commander WHERE x.race=r.id AND child.decision IS NULL
 );
CREATE VIEW topic_states AS
SELECT o.id, o.archived_at, CASE
 WHEN o.archived_at IS NOT NULL THEN 'archived'
 WHEN EXISTS (SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id AND (
  t.status IN ('waiting_for_approval','needs_input') OR
  (t.status IN ('interrupted','failed') AND t.reply_review->>'$.dismissed' IS NOT 1) OR
  (t.status='completed' AND t.reply_review->>'$.kind' IN ('reply','unknown') AND t.reply_review->>'$.dismissed' IS NOT 1)
 ) AND NOT EXISTS(SELECT 1 FROM inactive_racers i WHERE i.id=t.id)) THEN 'needs_you'
 WHEN EXISTS (SELECT 1 FROM ready_races r WHERE r.topic=o.id AND NOT r.automatic) THEN 'needs_you'
 WHEN EXISTS (SELECT 1 FROM races r WHERE r.topic=o.id AND r.decision IS NULL) THEN 'working'
 WHEN EXISTS (SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id)
 AND NOT EXISTS (SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id AND (t.status NOT IN ('completed','interrupted','failed') OR t.reply_review->>'$.kind'='checking') AND NOT EXISTS(SELECT 1 FROM inactive_racers i WHERE i.id=t.id)) THEN 'done'
 ELSE 'working' END AS status FROM topics o;

CREATE TABLE IF NOT EXISTS session_forks (
 task TEXT PRIMARY KEY REFERENCES tasks(id), parent TEXT NOT NULL REFERENCES tasks(id),
 cutoff INTEGER NOT NULL, base TEXT NOT NULL, thread TEXT, turn TEXT, account TEXT
);

-- Only opted-in rounds have checks. A new claim invalidates that checkout's
-- evidence, including late completions from the previous version.
CREATE TABLE IF NOT EXISTS race_acceptance (
 race TEXT PRIMARY KEY REFERENCES races(id) ON DELETE CASCADE, plan TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS race_checks (
 race TEXT NOT NULL REFERENCES race_acceptance(race) ON DELETE CASCADE,
 root TEXT NOT NULL, version TEXT UNIQUE NOT NULL, tree TEXT,
 state TEXT NOT NULL, passed INTEGER NOT NULL DEFAULT 0,
 details TEXT NOT NULL DEFAULT '[]', PRIMARY KEY (race,root)
);
CREATE TRIGGER IF NOT EXISTS reset_race_checks AFTER UPDATE OF status ON tasks
WHEN new.status='running' AND old.status<>'running' BEGIN
 DELETE FROM race_checks WHERE root IN (SELECT root FROM race_tasks WHERE id=new.id);
END;
CREATE TRIGGER IF NOT EXISTS reset_parent_checks AFTER UPDATE OF decision ON races
WHEN new.decision IS NOT NULL AND new.commander IS NOT NULL BEGIN
 DELETE FROM race_checks WHERE root IN (SELECT root FROM race_tasks WHERE id=new.commander);
END;
