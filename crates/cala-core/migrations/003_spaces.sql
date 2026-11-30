INSERT OR IGNORE INTO projects(id,name,workdir) VALUES ('inspiration','Inspiration',:inspiration);
CREATE TABLE IF NOT EXISTS spaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    inspiration_id TEXT NOT NULL UNIQUE REFERENCES projects(id),
    feishu_account TEXT NOT NULL DEFAULT 'default',
    default_provider TEXT NOT NULL DEFAULT 'codex'
);
CREATE TABLE IF NOT EXISTS space_projects (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    space_id TEXT NOT NULL REFERENCES spaces(id)
);
INSERT OR IGNORE INTO spaces(id,name,inspiration_id) VALUES ('personal','Personal','inspiration');
INSERT OR IGNORE INTO space_projects SELECT id,'personal' FROM projects;
CREATE TABLE IF NOT EXISTS feishu_space_bases (
    space_id TEXT PRIMARY KEY REFERENCES spaces(id),
    target TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS feishu_accounts(id TEXT PRIMARY KEY, name TEXT NOT NULL);
INSERT OR IGNORE INTO feishu_accounts VALUES ('default','默认账号');
CREATE TABLE IF NOT EXISTS feishu_binding_accounts(kind TEXT NOT NULL,target TEXT NOT NULL,account TEXT NOT NULL REFERENCES feishu_accounts(id),PRIMARY KEY(kind,target));
