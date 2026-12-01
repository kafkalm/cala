-- Old evidence has no reliable timestamp; leave it unknown.
ALTER TABLE radar_evidence ADD COLUMN received_at INTEGER;
CREATE TRIGGER radar_evidence_received AFTER INSERT ON radar_evidence
WHEN NEW.received_at IS NULL BEGIN
  UPDATE radar_evidence SET received_at=unixepoch()*1000 WHERE rowid=NEW.rowid;
END;
CREATE INDEX radar_findings_project ON radar_findings(project);
