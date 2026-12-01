-- Legacy Codex kept approvalPolicy=on-request even with full filesystem access.
UPDATE tasks SET autonomy = CASE WHEN (SELECT reviewer FROM sessions WHERE task_id=tasks.id)='auto_review' THEN 'approve_for_me' ELSE 'ask_for_approval' END WHERE autonomy IN ('workspace-write','supervised','full-access');
UPDATE orchestration_roots SET autonomy = CASE WHEN reviewer='auto_review' THEN 'approve_for_me' ELSE 'ask_for_approval' END WHERE autonomy IN ('workspace-write','supervised','full-access');
UPDATE sessions SET next_config=json_set(json_remove(next_config,'$.access','$.reviewer'),'$.permission_mode',
    CASE WHEN json_extract(next_config,'$.reviewer')='auto_review' THEN 'approve_for_me' ELSE 'ask_for_approval' END)
WHERE json_type(next_config,'$.access')='text';
UPDATE sessions SET effective_config=json_set(json_remove(effective_config,'$.access','$.reviewer'),'$.permission_mode',
    CASE WHEN json_extract(effective_config,'$.reviewer')='auto_review' THEN 'approve_for_me' ELSE 'ask_for_approval' END)
WHERE json_type(effective_config,'$.access')='text';
