ALTER TABLE spaces ADD COLUMN feishu_connections TEXT;
ALTER TABLE spaces ADD COLUMN slack_connections TEXT;
UPDATE spaces SET feishu_connections=json_array(feishu_account);
CREATE TABLE codex_accounts(
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    priority INTEGER NOT NULL
);
INSERT INTO codex_accounts VALUES ('default','Codex CLI',0);
CREATE TABLE project_accounts(
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    account TEXT REFERENCES codex_accounts(id),
    auto_switch INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE task_accounts(
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    account TEXT NOT NULL REFERENCES codex_accounts(id),
    auto_switch INTEGER NOT NULL DEFAULT 0
);
ALTER TABLE task_accounts ADD COLUMN next_account TEXT REFERENCES codex_accounts(id);
CREATE TRIGGER assign_task_account AFTER INSERT ON tasks BEGIN
    INSERT INTO task_accounts(task_id,account,auto_switch) SELECT NEW.id, COALESCE(p.account,(SELECT id FROM codex_accounts ORDER BY priority,id LIMIT 1)), COALESCE(p.auto_switch,0)
    FROM topics t LEFT JOIN project_accounts p ON p.project_id=t.project_id WHERE t.id=NEW.topic_id;
END;
INSERT INTO task_accounts(task_id,account,auto_switch) SELECT id,'default',0 FROM tasks;
ALTER TABLE session_switches ADD COLUMN account TEXT REFERENCES codex_accounts(id);
CREATE TABLE slack_bindings(
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    UNIQUE(account,target)
);
CREATE TABLE remote_channels(
    host TEXT NOT NULL,
    project TEXT NOT NULL,
    space TEXT NOT NULL REFERENCES spaces(id),
    platform TEXT NOT NULL,
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY (host,project,platform),
    UNIQUE(platform,account,target)
);
CREATE TABLE external_channels(
    project_id TEXT NOT NULL REFERENCES projects(id),
    platform TEXT NOT NULL,
    owner TEXT NOT NULL,
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY(project_id,platform)
);

CREATE TRIGGER local_feishu_destination AFTER INSERT ON feishu_bindings WHEN NEW.kind='chat' BEGIN
 DELETE FROM external_channels WHERE project_id=NEW.project_id AND platform='feishu';
END;
CREATE TRIGGER local_slack_destination AFTER INSERT ON slack_bindings BEGIN
 DELETE FROM external_channels WHERE project_id=NEW.project_id AND platform='slack';
END;
CREATE TABLE quota_wait(
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    account TEXT NOT NULL REFERENCES codex_accounts(id),
    model TEXT,
    resets_at INTEGER NOT NULL
);
CREATE TRIGGER cancel_quota_wait_on_run AFTER UPDATE OF status ON tasks WHEN NEW.status<>'interrupted' BEGIN
    DELETE FROM quota_wait WHERE task_id=NEW.id;
END;
CREATE TRIGGER cancel_quota_wait_on_policy AFTER UPDATE OF auto_switch ON task_accounts WHEN NEW.auto_switch=0 BEGIN
    DELETE FROM quota_wait WHERE task_id=NEW.task_id;
END;
