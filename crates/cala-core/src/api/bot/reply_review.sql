CREATE TABLE IF NOT EXISTS bot_agent (
    id INTEGER PRIMARY KEY CHECK(id=1),
    selection TEXT NOT NULL
);

-- Avoid scanning the tool and streaming events between the last few messages.
CREATE INDEX IF NOT EXISTS review_context ON events(task_id,id)
 WHERE kind IN ('completed','started','message.steered','session.agent_switched','request.answered');

-- Review completion and dismissal can change a lane while the Task stays completed.
DROP TRIGGER IF EXISTS bot_follow_status;
CREATE TRIGGER bot_follow_status AFTER UPDATE OF status,reply_review ON tasks
 WHEN (NEW.status<>OLD.status OR NEW.reply_review IS NOT OLD.reply_review)
 AND EXISTS(SELECT 1 FROM bot_watches WHERE topic=NEW.topic_id) BEGIN
 UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=NEW.topic_id) WHERE topic=NEW.topic_id;
END;
CREATE TRIGGER IF NOT EXISTS bot_follow_archive AFTER UPDATE OF archived_at ON topics
 WHEN NEW.archived_at IS NOT OLD.archived_at BEGIN
 UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=NEW.id) WHERE topic=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS bot_follow_race AFTER UPDATE OF decision ON races
 WHEN NEW.decision IS NOT OLD.decision BEGIN
 UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=NEW.topic) WHERE topic=NEW.topic;
END;
PRAGMA user_version=16;
