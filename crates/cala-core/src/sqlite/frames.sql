-- A delta only ever references an earlier, complete delta in this task.
-- Large completed commands keep their routing fields as JSON for SQL filters.
ALTER TABLE events ADD COLUMN frame_base INTEGER REFERENCES events(id);
ALTER TABLE events ADD COLUMN frame_gzip BLOB;

CREATE INDEX pending_command_frames_by_task ON events(task_id,id)
WHERE kind='agent.frame' AND frame_gzip IS NULL AND octet_length(payload)>=4096
  AND payload->>'$.method' IN ('item/started','item/completed')
  AND payload->>'$.params.item.type'='commandExecution';

CREATE VIEW pending_command_frames AS
SELECT task_id,id,payload FROM events
WHERE kind='agent.frame' AND frame_gzip IS NULL AND octet_length(payload)>=4096
  AND payload->>'$.method' IN ('item/started','item/completed')
  AND payload->>'$.params.item.type'='commandExecution';
