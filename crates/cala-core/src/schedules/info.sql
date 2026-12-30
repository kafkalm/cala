SELECT s.id,s.name,s.prompt,s.zone,s.time,s.days,s.enabled,s.next_at,
    s.updated_at,json_extract(s.settings,'$.project'),p.name,json_extract(s.settings,'$.space'),
    CASE WHEN s.execution='legacy_bot' THEN EXISTS(
        SELECT 1 FROM legacy_schedule_activity WHERE schedule=s.id AND state!='waiting')
        ELSE active.status='running' AND active.id IS NOT NULL END,
    s.task,t.title,owner.id,owner.archived_at IS NOT NULL,t.status,
    CASE WHEN s.execution='legacy_bot' THEN
             CASE WHEN EXISTS(SELECT 1 FROM legacy_schedule_activity WHERE schedule=s.id AND state='waiting') THEN 'input' END
         WHEN p.id IS NULL OR (s.target_task IS NOT NULL AND t.id IS NULL)
              OR (s.target_topic IS NOT NULL AND dest.id IS NULL) OR dest.archived_at IS NOT NULL
              OR t.id IN (SELECT id FROM inactive_racers) THEN 'target'
         WHEN t.status='waiting_for_approval' OR active.status='waiting_for_approval' THEN 'approval'
         WHEN t.status='needs_input' OR active.status='needs_input' THEN 'input'
         WHEN t.status='running' AND active.id IS NULL THEN 'session'
         WHEN t.status='queued' THEN 'firstTurn'
         WHEN (t.status IN ('failed','interrupted') OR t.reply_review->>'$.kind'='reply')
              AND NOT coalesce(t.reply_review->>'$.dismissed',0) THEN 'attention'
         WHEN t.id IS NOT NULL AND (EXISTS (SELECT 1 FROM session_switches WHERE task_id=t.id AND state='pending')
              OR (SELECT payload->>'$.status' FROM events WHERE task_id=t.id AND kind='session.compact' ORDER BY id DESC LIMIT 1)='running') THEN 'maintenance'
    END,s.rule,s.execution,s.owner_topic,s.target_topic,s.target_task,s.settings,owner.title,dest.title,dest.id,dest.archived_at IS NOT NULL,
    CASE WHEN t.status='failed' THEN last.id=(SELECT id FROM metric_events
        WHERE task_id=t.id AND kind='started' ORDER BY id DESC LIMIT 1) END
FROM schedules s LEFT JOIN projects p ON p.id=json_extract(s.settings,'$.project')
LEFT JOIN visible_tasks t ON t.id=coalesce(s.task,s.target_task)
LEFT JOIN topics owner ON owner.id=coalesce(s.owner_topic,CASE WHEN s.task IS NOT NULL THEN t.topic_id END)
LEFT JOIN topics dest ON dest.id=coalesce(s.target_topic,t.topic_id)
-- A new-session plan must wait for its previous turn, not for unrelated
-- follow-up conversations that happen to reuse that turn's Task.
LEFT JOIN events last ON last.id=(SELECT max(start) FROM schedule_runs WHERE schedule=s.id)
LEFT JOIN tasks active ON active.id=last.task_id AND active.status IN ('running','waiting_for_approval','needs_input')
    AND last.id=(SELECT id FROM metric_events WHERE task_id=last.task_id AND kind='started' ORDER BY id DESC LIMIT 1)
