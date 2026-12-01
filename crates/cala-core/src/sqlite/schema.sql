CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    workdir TEXT NOT NULL,
    default_provider TEXT NOT NULL DEFAULT 'codex',
    default_worktree INTEGER NOT NULL DEFAULT 0,
    default_model TEXT,
    default_connection_id TEXT REFERENCES model_connections(id)
);

CREATE TABLE topics (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id),
    title TEXT NOT NULL,
    orchestrate INTEGER NOT NULL DEFAULT 0,
    worktree INTEGER NOT NULL DEFAULT 0,
    prompt TEXT,
    entry_task_id TEXT REFERENCES tasks(id),
    archived_at INTEGER,
    worktree_activity_at INTEGER
);

CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id),
    title TEXT NOT NULL,
    prompt TEXT NOT NULL,
    status TEXT NOT NULL,
    permission_mode TEXT NOT NULL
);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),
    provider_id TEXT,
    active_turn_id TEXT,
    provider_name TEXT NOT NULL DEFAULT 'codex',
    next_config TEXT,
    effective_config TEXT,
    connection_id TEXT REFERENCES model_connections(id)
);

CREATE TABLE events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT REFERENCES tasks(id),
    kind TEXT NOT NULL,
    payload TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE requests (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    rpc_id TEXT NOT NULL,
    method TEXT NOT NULL,
    params TEXT NOT NULL,
    status TEXT NOT NULL,
    response TEXT
);

CREATE TABLE feishu_bindings (
    project_id TEXT NOT NULL REFERENCES projects(id),
    kind TEXT NOT NULL CHECK(kind IN ('chat','base')),
    target TEXT NOT NULL,
    PRIMARY KEY(project_id,kind),
    UNIQUE(kind,target)
);

CREATE TABLE spaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    inspiration_id TEXT NOT NULL UNIQUE REFERENCES projects(id),
    feishu_account TEXT NOT NULL DEFAULT 'default',
    feishu_connections TEXT,
    slack_connections TEXT,
    icon TEXT NOT NULL DEFAULT ''
);

CREATE TABLE space_projects (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    space_id TEXT NOT NULL REFERENCES spaces(id)
);

CREATE TABLE feishu_space_bases (
    space_id TEXT PRIMARY KEY REFERENCES spaces(id),
    target TEXT NOT NULL UNIQUE
);

CREATE TABLE feishu_accounts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL
);

CREATE TABLE feishu_binding_accounts (
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    account TEXT NOT NULL REFERENCES feishu_accounts(id),
    PRIMARY KEY(kind,target)
);

CREATE TABLE task_execution (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    model TEXT,
    worktree TEXT
);

CREATE TABLE project_orchestrators (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    provider TEXT NOT NULL,
    model TEXT
);

CREATE TABLE orchestration_roots (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    provider TEXT NOT NULL,
    model TEXT,
    permission_mode TEXT NOT NULL,
    account TEXT REFERENCES codex_accounts(id),
    connection_id TEXT REFERENCES model_connections(id)
);

CREATE TABLE delegations (
    commander_id TEXT NOT NULL REFERENCES orchestration_roots(task_id),
    request_id TEXT NOT NULL,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    instructions TEXT NOT NULL,
    rework INTEGER NOT NULL,
    state TEXT NOT NULL,
    result TEXT,
    PRIMARY KEY(commander_id, request_id)
);

CREATE TABLE session_switches (
    task_id TEXT NOT NULL REFERENCES tasks(id),
    request_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    model TEXT,
    prompt TEXT,
    state TEXT NOT NULL,
    account TEXT REFERENCES codex_accounts(id),
    model_provider_id TEXT,
    PRIMARY KEY(task_id,request_id)
);

CREATE TABLE pairing_invites (
    digest BLOB PRIMARY KEY NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE TABLE paired_devices (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    token_digest BLOB UNIQUE NOT NULL,
    paired_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE pairing_host (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    host_id TEXT NOT NULL,
    local_url TEXT,
    remote_url TEXT
);

CREATE TABLE peer_operations (
    id TEXT PRIMARY KEY NOT NULL,
    fingerprint BLOB NOT NULL,
    status INTEGER,
    creates_task INTEGER NOT NULL,
    result BLOB
);

CREATE TABLE codex_accounts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    priority INTEGER NOT NULL
);

CREATE TABLE project_accounts (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    account TEXT REFERENCES codex_accounts(id),
    auto_switch INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE task_accounts (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    account TEXT NOT NULL REFERENCES codex_accounts(id),
    auto_switch INTEGER NOT NULL DEFAULT 0,
    next_account TEXT REFERENCES codex_accounts(id)
);

CREATE TABLE slack_bindings (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    UNIQUE(account,target)
);

CREATE TABLE remote_channels (
    host TEXT NOT NULL,
    project TEXT NOT NULL,
    space TEXT NOT NULL REFERENCES spaces(id),
    platform TEXT NOT NULL,
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY (host,project,platform),
    UNIQUE(platform,account,target)
);

CREATE TABLE external_channels (
    project_id TEXT NOT NULL REFERENCES projects(id),
    platform TEXT NOT NULL,
    owner TEXT NOT NULL,
    account TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY(project_id,platform)
);

CREATE TABLE quota_wait (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id),
    account TEXT NOT NULL REFERENCES codex_accounts(id),
    model TEXT,
    resets_at INTEGER NOT NULL
);

CREATE TABLE project_radars (
    project TEXT PRIMARY KEY REFERENCES projects(id),
    auto_start INTEGER NOT NULL DEFAULT 0,
    running INTEGER NOT NULL DEFAULT 1,
    generation INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE radar_sources (
    id TEXT PRIMARY KEY,
    project TEXT NOT NULL REFERENCES projects(id),
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    account TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    since INTEGER NOT NULL DEFAULT (unixepoch()),
    cursor TEXT,
    next_poll INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    removed INTEGER NOT NULL DEFAULT 0,
    UNIQUE(project,kind,target,account)
);

CREATE TABLE radar_findings (
    id TEXT PRIMARY KEY,
    project TEXT NOT NULL REFERENCES projects(id),
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0,
    auto_start INTEGER NOT NULL,
    retry_at INTEGER NOT NULL DEFAULT 0,
    start_error TEXT,
    topic_id TEXT UNIQUE REFERENCES topics(id),
    UNIQUE(project,title)
);

CREATE TABLE radar_evidence (
    source TEXT NOT NULL REFERENCES radar_sources(id),
    external_id TEXT NOT NULL,
    body TEXT NOT NULL,
    url TEXT,
    finding TEXT REFERENCES radar_findings(id),
    analyzed INTEGER NOT NULL DEFAULT 0,
    retry_at INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    received_at INTEGER DEFAULT (unixepoch()*1000),
    PRIMARY KEY(source,external_id)
);

CREATE TABLE radar_scanners (
    channel TEXT PRIMARY KEY,
    concurrency INTEGER NOT NULL CHECK (concurrency BETWEEN 1 AND 65535)
);

CREATE TABLE model_connections (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    adapter TEXT NOT NULL,
    base_url TEXT NOT NULL
);

CREATE UNIQUE INDEX one_open_delegation ON delegations(task_id) WHERE state IN ('pending','running');

CREATE INDEX delegation_origin ON delegations(task_id, rework);

CREATE UNIQUE INDEX one_pending_switch ON session_switches(task_id) WHERE state='pending';

CREATE INDEX session_ready_by_task ON events(task_id,id) WHERE kind='session.ready';

CREATE INDEX session_history_by_task ON events(task_id,id);

CREATE INDEX radar_queue ON radar_evidence(analyzed,retry_at);

CREATE INDEX radar_evidence_finding ON radar_evidence(finding);

CREATE INDEX radar_sources_due ON radar_sources(kind, next_poll) WHERE enabled;

CREATE INDEX card_events_by_task ON events(task_id,id)
WHERE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered','request.expired','completed','failed','interrupted')
   OR (kind='agent.frame' AND json_extract(payload,'$.method') IN ('thread/tokenUsage/updated','turn/completed'));

CREATE INDEX monitor_turn_window ON events(created_at,task_id) WHERE kind='turn.started';

CREATE INDEX tasks_by_topic_status ON tasks(topic_id,status);

CREATE INDEX radar_findings_project ON radar_findings(project);

CREATE VIEW card_events AS
SELECT task_id,id,CAST(round(unixepoch(created_at,'subsec')*1000) AS INTEGER) AS at,
  CASE WHEN kind='agent.frame' THEN json_extract(payload,'$.method') ELSE kind END AS event,
  CASE kind WHEN 'turn.started' THEN json_object('thread',json_extract(payload,'$.thread_id'),'turn',json_extract(payload,'$.turn_id'))
    WHEN 'request.pending' THEN json_object('id',json_extract(payload,'$.id'),'blocking',coalesce(json_extract(payload,'$.interaction.blocking'),1))
    WHEN 'request.answered' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'request.expired' THEN json_object('id',json_extract(payload,'$.id'))
    WHEN 'agent.frame' THEN json_object('thread',json_extract(payload,'$.params.threadId'),
        'turn',coalesce(json_extract(payload,'$.params.turn.id'),json_extract(payload,'$.params.turnId')),
        'total',json_extract(payload,'$.params.tokenUsage.total'),
        'usage',json_extract(payload,'$.params.turn.error.usage'),
        'claude',json_extract(payload,'$.params.turn.error.type'),
        'stopReason',json_extract(payload,'$.params.turn.error.stopReason'))
    ELSE '{}' END AS data
FROM events
WHERE kind IN ('started','turn.started','session.agent_switched','request.pending','request.answered','request.expired','completed','failed','interrupted')
   OR (kind='agent.frame' AND json_extract(payload,'$.method') IN ('thread/tokenUsage/updated','turn/completed'));

CREATE VIEW project_provider AS
 SELECT p.id, COALESCE(p.default_connection_id,
   CASE WHEN p.default_provider='codex' AND chosen.id!='default' THEN 'account-'||chosen.id ELSE 'native-'||p.default_provider END) AS provider_id
 FROM projects p LEFT JOIN project_accounts a ON a.project_id=p.id
 LEFT JOIN codex_accounts chosen ON chosen.id=coalesce(a.account,(SELECT id FROM codex_accounts ORDER BY priority,id LIMIT 1));

CREATE VIEW topic_states AS
SELECT o.id, o.archived_at, CASE
  WHEN o.archived_at IS NOT NULL THEN 'archived'
  WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status IN ('waiting_for_approval','needs_input','interrupted','failed')) THEN 'needs_you'
  WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id)
   AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status<>'completed') THEN 'done'
  ELSE 'working' END AS status
FROM topics o;

CREATE TRIGGER assign_task_account AFTER INSERT ON tasks BEGIN
    INSERT INTO task_accounts(task_id,account,auto_switch) SELECT NEW.id, COALESCE(p.account,(SELECT id FROM codex_accounts ORDER BY priority,id LIMIT 1)), COALESCE(p.auto_switch,0)
    FROM topics t LEFT JOIN project_accounts p ON p.project_id=t.project_id WHERE t.id=NEW.topic_id;
END;

CREATE TRIGGER local_feishu_destination AFTER INSERT ON feishu_bindings WHEN NEW.kind='chat' BEGIN
 DELETE FROM external_channels WHERE project_id=NEW.project_id AND platform='feishu';
END;

CREATE TRIGGER local_slack_destination AFTER INSERT ON slack_bindings BEGIN
 DELETE FROM external_channels WHERE project_id=NEW.project_id AND platform='slack';
END;

CREATE TRIGGER cancel_quota_wait_on_run AFTER UPDATE OF status ON tasks WHEN NEW.status<>'interrupted' BEGIN
    DELETE FROM quota_wait WHERE task_id=NEW.id;
END;

CREATE TRIGGER cancel_quota_wait_on_policy AFTER UPDATE OF auto_switch ON task_accounts WHEN NEW.auto_switch=0 BEGIN
    DELETE FROM quota_wait WHERE task_id=NEW.task_id;
END;

CREATE TRIGGER register_codex_provider AFTER INSERT ON codex_accounts WHEN NEW.id!='default' BEGIN
 INSERT INTO model_connections VALUES ('account-'||NEW.id,NEW.name,'codex_account','');
END;

CREATE TRIGGER worktree_task_activity AFTER INSERT ON events
WHEN NEW.kind IN ('started','completed','failed','interrupted','session.config_selected','session.agent_switched')
BEGIN
    UPDATE topics SET worktree_activity_at=CAST(round(unixepoch(NEW.created_at,'subsec')*1000) AS INTEGER)
    WHERE id=(SELECT topic_id FROM tasks WHERE id=NEW.task_id) AND worktree=1;
END;

CREATE TRIGGER worktree_archive_activity AFTER UPDATE OF archived_at ON topics
WHEN NEW.worktree=1 AND OLD.archived_at IS NOT NEW.archived_at
BEGIN
    UPDATE topics SET worktree_activity_at=CAST(round(unixepoch('subsec')*1000) AS INTEGER) WHERE id=NEW.id;
END;

INSERT INTO feishu_accounts(id,name) VALUES ('default','默认账号');
INSERT INTO codex_accounts(id,name,priority) VALUES ('default','Codex CLI',0);
INSERT INTO pairing_host(singleton,host_id) VALUES (1,lower(hex(randomblob(16))));
INSERT INTO model_connections(id,name,adapter,base_url) VALUES
    ('native-codex','Default login','native',''),
    ('native-claude','Default login','native',''),
    ('native-gemini','Default login','native',''),
    ('native-opencode','Default login','native','');
