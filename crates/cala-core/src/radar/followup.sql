-- Only reports classified after a Topic was started can be pending.
CREATE INDEX IF NOT EXISTS radar_followups ON radar_evidence(finding) WHERE pending_followup=1;
CREATE INDEX IF NOT EXISTS radar_starts ON radar_findings(retry_at,id) WHERE auto_start=1;
CREATE INDEX IF NOT EXISTS radar_thread ON radar_evidence(source,substr(url,1,instr(url||'#','#')-1))
    WHERE url IS NOT NULL AND finding IS NOT NULL;

-- Pausing the scanner preserves queued work. Turning off automation cancels it.
CREATE TRIGGER IF NOT EXISTS radar_manual AFTER UPDATE OF auto_start ON project_radars
WHEN OLD.auto_start AND NOT NEW.auto_start BEGIN
    UPDATE radar_findings SET auto_start=0 WHERE project=NEW.project AND auto_start=1;
    UPDATE radar_evidence SET pending_followup=0 WHERE pending_followup=1 AND finding IN
        (SELECT id FROM radar_findings WHERE project=NEW.project);
END;
CREATE TRIGGER IF NOT EXISTS radar_archive AFTER UPDATE OF archived_at ON topics
WHEN NEW.archived_at IS NOT NULL BEGIN
    UPDATE radar_evidence SET pending_followup=0 WHERE pending_followup=1 AND finding=
        (SELECT id FROM radar_findings WHERE topic_id=NEW.id);
END;
PRAGMA user_version=20;
