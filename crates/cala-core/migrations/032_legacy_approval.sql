-- 027 originally mapped old full-access/on-request to full_access/never.
-- Old configuration events retain the user's reviewer; current-version events
-- record permission_mode instead. Respect later explicit selections.
CREATE TEMP TABLE legacy_review AS
 SELECT t.id,
    CASE WHEN s.reviewer='auto_review' THEN 'approve_for_me' ELSE 'ask_for_approval' END AS mode
 FROM tasks t JOIN sessions s ON s.task_id=t.id
 WHERE t.autonomy='full_access' AND s.provider_name='codex'
 AND EXISTS(SELECT 1 FROM events e WHERE e.task_id=t.id AND e.kind='session.ready'
            AND json_extract(e.payload,'$.configuration.access')='full-access')
 AND NOT EXISTS(SELECT 1 FROM events e WHERE e.task_id=t.id AND e.kind='session.config_selected'
                AND json_type(e.payload,'$.permission_mode')='text');

UPDATE tasks SET autonomy=(SELECT mode FROM legacy_review WHERE id=tasks.id)
 WHERE id IN (SELECT id FROM legacy_review);
UPDATE sessions SET effective_config=json_set(effective_config,'$.permission_mode',
 CASE WHEN json_extract((SELECT payload FROM events WHERE task_id=sessions.task_id
       AND kind='session.ready' ORDER BY id DESC LIMIT 1),'$.configuration.reviewer')='auto_review'
      THEN 'approve_for_me' ELSE 'ask_for_approval' END)
 WHERE json_extract(effective_config,'$.permission_mode')='full_access'
 AND json_extract((SELECT payload FROM events WHERE task_id=sessions.task_id AND kind='session.ready'
                   ORDER BY id DESC LIMIT 1),'$.configuration.access')='full-access';
UPDATE sessions SET next_config=json_set(next_config,'$.permission_mode',
 CASE WHEN json_extract((SELECT payload FROM events WHERE task_id=sessions.task_id
       AND kind='session.config_selected' ORDER BY id DESC LIMIT 1),'$.reviewer')='auto_review'
      THEN 'approve_for_me' ELSE 'ask_for_approval' END)
 WHERE json_extract(next_config,'$.permission_mode')='full_access'
 AND json_extract((SELECT payload FROM events WHERE task_id=sessions.task_id
                   AND kind='session.config_selected' ORDER BY id DESC LIMIT 1),'$.access')='full-access';
-- Worker templates are immutable; an old session start establishes their age.
UPDATE orchestration_roots SET autonomy=CASE WHEN reviewer='auto_review' THEN 'approve_for_me'
 ELSE 'ask_for_approval' END WHERE autonomy='full_access'
 AND EXISTS(SELECT 1 FROM events e WHERE e.task_id=orchestration_roots.task_id AND e.kind='session.ready'
            AND json_type(e.payload,'$.configuration.access')='text');
DROP TABLE legacy_review;
