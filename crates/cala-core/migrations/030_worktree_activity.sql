-- Persist the retention clock independently of the archive flag so restoring a
-- completed Topic starts a fresh grace period too.
ALTER TABLE topics ADD COLUMN worktree_activity_at INTEGER;
UPDATE topics SET worktree_activity_at = nullif(max(coalesce(archived_at,0),coalesce((
    SELECT max(CAST(round(unixepoch(e.created_at,'subsec')*1000) AS INTEGER))
    FROM tasks t JOIN events e ON t.id=e.task_id
    WHERE t.topic_id=topics.id AND e.kind IN
      ('started','completed','failed','interrupted','session.config_selected','session.agent_switched')
),0)),0) WHERE worktree=1;

CREATE TRIGGER worktree_task_activity AFTER INSERT ON events
WHEN NEW.kind IN ('started','completed','failed','interrupted','session.config_selected','session.agent_switched')
BEGIN
    UPDATE topics SET worktree_activity_at=CAST(round(unixepoch(NEW.created_at,'subsec')*1000) AS INTEGER)
    WHERE id=(SELECT topic_id FROM tasks WHERE id=NEW.task_id) AND worktree=1;
END;

CREATE TRIGGER worktree_archive_activity AFTER UPDATE OF archived_at ON topics
WHEN NEW.worktree=1 AND OLD.archived_at IS NOT NEW.archived_at
BEGIN
    UPDATE topics SET worktree_activity_at=CAST(round(unixepoch('subsec')*1000) AS INTEGER) WHERE id=NEW.id;
END;
