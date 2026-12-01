INSERT INTO model_connections(id,name,kind,base_url) VALUES
 ('native-codex','Default login','native',''),('native-claude','Default login','native',''),
 ('native-gemini','Default login','native',''),('native-opencode','Default login','native','');
INSERT INTO model_connections SELECT 'account-'||id,name,'codex_account','' FROM codex_accounts WHERE id!='default';
CREATE TRIGGER register_codex_provider AFTER INSERT ON codex_accounts WHEN NEW.id!='default' BEGIN
 INSERT INTO model_connections VALUES ('account-'||NEW.id,NEW.name,'codex_account','');
END;
ALTER TABLE session_switches ADD COLUMN model_provider_id TEXT;
CREATE VIEW project_provider AS
 SELECT p.id, COALESCE(p.default_connection_id,
   CASE WHEN p.default_provider='codex' AND chosen.id!='default' THEN 'account-'||chosen.id ELSE 'native-'||p.default_provider END) AS provider_id
 FROM projects p LEFT JOIN project_accounts a ON a.project_id=p.id
 LEFT JOIN codex_accounts chosen ON chosen.id=coalesce(a.account,(SELECT id FROM codex_accounts ORDER BY priority,id LIMIT 1));
UPDATE sessions SET next_config=json_remove(json_set(next_config,'$.provider_id',coalesce(json_extract(next_config,'$.provider_id'),
 CASE WHEN json_extract(next_config,'$.agent')='codex' AND json_extract(next_config,'$.account')!='default' THEN 'account-'||json_extract(next_config,'$.account') ELSE 'native-'||json_extract(next_config,'$.agent') END)),'$.account') WHERE next_config IS NOT NULL;
UPDATE sessions SET effective_config=json_remove(json_set(effective_config,'$.provider_id',coalesce(json_extract(effective_config,'$.provider_id'),
 CASE WHEN json_extract(effective_config,'$.agent')='codex' AND json_extract(effective_config,'$.account')!='default' THEN 'account-'||json_extract(effective_config,'$.account') ELSE 'native-'||json_extract(effective_config,'$.agent') END)),'$.account') WHERE effective_config IS NOT NULL;
