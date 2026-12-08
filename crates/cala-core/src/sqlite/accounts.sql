ALTER TABLE codex_accounts RENAME TO subscription_accounts;
ALTER TABLE subscription_accounts ADD COLUMN source TEXT NOT NULL DEFAULT 'chatgpt';
DROP TRIGGER register_codex_provider;
CREATE TRIGGER register_subscription_provider AFTER INSERT ON subscription_accounts
WHEN NEW.id NOT IN ('default','claude-default') BEGIN
 INSERT INTO model_connections VALUES (
 CASE NEW.source WHEN 'claude' THEN 'claude-account-' ELSE 'account-' END || NEW.id,
 NEW.name, CASE NEW.source WHEN 'claude' THEN 'claude_account' ELSE 'codex_account' END,'');
END;
INSERT INTO subscription_accounts VALUES('claude-default','Claude Code',0,'claude');
INSERT INTO source_policies VALUES('claude',0);
INSERT INTO model_connections VALUES('claude-pool','Claude','claude_pool','');
DROP VIEW project_provider;
DROP TRIGGER assign_task_account;
CREATE VIEW project_provider AS
 SELECT p.id, COALESCE(p.default_connection_id,
   CASE WHEN p.default_provider='codex' AND a.account IS NOT NULL THEN
     CASE WHEN a.account='default' THEN 'native-codex' ELSE 'account-'||a.account END
   WHEN p.default_provider='codex' THEN 'chatgpt-pool'
   WHEN p.default_provider='claude' THEN 'claude-pool'
   ELSE 'native-'||p.default_provider END) AS provider_id
 FROM projects p LEFT JOIN project_accounts a ON a.project_id=p.id;

CREATE TRIGGER assign_task_account AFTER INSERT ON tasks BEGIN
    INSERT INTO task_accounts(task_id,account,auto_switch) SELECT NEW.id, COALESCE(p.account,(SELECT id FROM subscription_accounts WHERE source='chatgpt' ORDER BY priority,id LIMIT 1)), COALESCE(p.auto_switch,0)
    FROM topics t LEFT JOIN project_accounts p ON p.project_id=t.project_id WHERE t.id=NEW.topic_id;
END;

INSERT OR IGNORE INTO model_connections VALUES('chatgpt-pool','ChatGPT','chatgpt_pool','');
UPDATE agent_defaults SET provider_id=CASE provider_id WHEN 'native-codex' THEN 'chatgpt-pool' WHEN 'native-claude' THEN 'claude-pool' END WHERE (agent='codex' AND provider_id='native-codex') OR (agent='claude' AND provider_id='native-claude');
PRAGMA user_version=7;
