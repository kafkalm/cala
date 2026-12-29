-- v16 installations may have single-project routes, or only channel bindings.
CREATE TABLE IF NOT EXISTS feishu_routes (
    account TEXT PRIMARY KEY REFERENCES feishu_accounts(id) ON DELETE CASCADE,
    role TEXT NOT NULL, project TEXT REFERENCES projects(id) ON DELETE SET NULL,
    visibility TEXT NOT NULL, grant_id TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS feishu_home ON feishu_routes(role) WHERE role='personal';
CREATE TABLE feishu_projects (
    account TEXT NOT NULL REFERENCES feishu_accounts(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    PRIMARY KEY(account,project_id)
);
INSERT INTO feishu_projects SELECT account,project FROM feishu_routes WHERE role='project' AND project IS NOT NULL;
UPDATE feishu_routes SET role='project',grant_id=NULL WHERE role!='personal';
ALTER TABLE feishu_routes DROP COLUMN project;

DROP TRIGGER local_feishu_destination;
ALTER TABLE feishu_bindings RENAME TO old_bindings;
CREATE TABLE feishu_bindings (
    project_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind='chat'),
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY(project_id,kind,account,target),
    FOREIGN KEY(account,project_id) REFERENCES feishu_projects(account,project_id) ON DELETE CASCADE
);
INSERT OR IGNORE INTO feishu_projects
 SELECT a.account,b.project_id FROM old_bindings b JOIN feishu_binding_accounts a USING(kind,target)
 WHERE b.kind='chat' AND NOT EXISTS(SELECT 1 FROM feishu_routes WHERE account=a.account AND role='personal');
INSERT INTO feishu_bindings
 SELECT b.project_id,b.kind,a.account,b.target FROM old_bindings b JOIN feishu_binding_accounts a USING(kind,target)
 JOIN feishu_projects p ON p.account=a.account AND p.project_id=b.project_id WHERE b.kind='chat';
DROP TABLE old_bindings;
DELETE FROM feishu_binding_accounts WHERE kind='chat';

DROP TRIGGER local_slack_destination;
ALTER TABLE external_channels RENAME TO old_external;
CREATE TABLE external_channels (
    project_id TEXT NOT NULL REFERENCES projects(id),
    platform TEXT NOT NULL, owner TEXT NOT NULL, account TEXT NOT NULL, target TEXT NOT NULL,
    legacy INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY(project_id,platform,owner,account,target)
);
CREATE UNIQUE INDEX external_slack ON external_channels(project_id,platform) WHERE platform='slack';
INSERT INTO external_channels SELECT *,platform='feishu' FROM old_external;
DROP TABLE old_external;
CREATE TRIGGER local_slack_destination AFTER INSERT ON slack_bindings BEGIN
 DELETE FROM external_channels WHERE project_id=NEW.project_id AND platform='slack';
END;

ALTER TABLE remote_channels RENAME TO old_remote;
CREATE TABLE remote_channels (
    host TEXT NOT NULL, project TEXT NOT NULL, space TEXT REFERENCES spaces(id),
    platform TEXT NOT NULL, account TEXT NOT NULL, target TEXT NOT NULL,
    PRIMARY KEY(host,project,platform,account,target)
);
CREATE UNIQUE INDEX remote_slack ON remote_channels(host,project,platform) WHERE platform='slack';
CREATE UNIQUE INDEX remote_slack_target ON remote_channels(platform,account,target) WHERE platform='slack';
INSERT INTO remote_channels SELECT * FROM old_remote WHERE platform!='feishu'
 OR account NOT IN (SELECT account FROM feishu_routes WHERE role='personal');
DROP TABLE old_remote;

-- The executor owns these projects. Keep membership when its last group is removed.
CREATE TABLE feishu_remote_projects (
    account TEXT NOT NULL REFERENCES feishu_accounts(id) ON DELETE CASCADE,
    host TEXT NOT NULL, project TEXT NOT NULL, name TEXT NOT NULL, space_name TEXT NOT NULL, icon TEXT,
    PRIMARY KEY(account,host,project)
);
INSERT OR IGNORE INTO feishu_remote_projects
 SELECT account,host,project,project,s.name,NULL FROM remote_channels c JOIN spaces s ON s.id=c.space WHERE platform='feishu';
CREATE TRIGGER remove_remote_groups AFTER DELETE ON feishu_remote_projects BEGIN
 DELETE FROM remote_channels WHERE platform='feishu' AND account=OLD.account AND host=OLD.host AND project=OLD.project;
END;
