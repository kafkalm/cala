ALTER TABLE topics ADD COLUMN archived_at INTEGER;
CREATE INDEX IF NOT EXISTS tasks_by_topic_status ON tasks(topic_id,status);
CREATE VIEW topic_states AS
SELECT o.id, o.archived_at, CASE
  WHEN o.archived_at IS NOT NULL THEN 'archived'
  WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status IN ('waiting_for_approval','needs_input','interrupted','failed')) THEN 'needs_you'
  WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id)
   AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status<>'completed') THEN 'done'
  ELSE 'working' END AS status
FROM topics o;
