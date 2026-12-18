-- Durable, host-local Bot conversations. The sequence is also the history cursor.
CREATE TABLE IF NOT EXISTS bot_flows (
 id TEXT PRIMARY KEY, settings TEXT NOT NULL, thread TEXT,
 state TEXT NOT NULL, token TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS bot_items (
 seq INTEGER PRIMARY KEY AUTOINCREMENT,
 id TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
 at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec')*1000 AS INTEGER)),
 flow TEXT REFERENCES bot_flows(id), kind TEXT NOT NULL, text TEXT NOT NULL,
 project TEXT, topic TEXT, task TEXT, data TEXT, answer TEXT, pending INTEGER NOT NULL DEFAULT 0,
 decision INTEGER NOT NULL DEFAULT 0, signature TEXT
);
CREATE INDEX IF NOT EXISTS bot_session_question ON events(task_id,json_extract(payload,'$.id')) WHERE kind='request.pending';
CREATE INDEX IF NOT EXISTS bot_by_flow ON bot_items(flow,seq);
CREATE INDEX IF NOT EXISTS bot_follows ON bot_items(topic,seq) WHERE kind IN ('follow','notice');
CREATE INDEX IF NOT EXISTS bot_decisions ON bot_items(seq) WHERE decision;
CREATE UNIQUE INDEX IF NOT EXISTS bot_pending ON bot_items(flow) WHERE pending;
CREATE TABLE IF NOT EXISTS bot_watches (
 topic TEXT PRIMARY KEY REFERENCES topics(id) ON DELETE CASCADE, status TEXT NOT NULL, unread INTEGER NOT NULL DEFAULT 0
);

-- Reference only the public Session projections. Never read requests.response or provider frames.
CREATE VIEW IF NOT EXISTS bot_session_history AS
 SELECT e.id AS seq, 'session-'||e.id AS id, CAST(unixepoch(e.created_at,'subsec')*1000 AS INTEGER) AS at,
 e.kind, t.title AS text, o.project_id AS project, o.id AS topic, t.id AS task,
 CASE WHEN e.kind='request.pending' THEN json_remove(e.payload,'$.interaction.detail')
 WHEN e.kind='request.answered' THEN
  (SELECT json_remove(p.payload,'$.interaction.detail') FROM events p WHERE p.task_id=e.task_id AND p.kind='request.pending'
    AND p.id<e.id AND json_extract(p.payload,'$.id')=json_extract(e.payload,'$.id') ORDER BY p.id DESC LIMIT 1)
 END AS data,
 CASE WHEN e.kind='request.answered' THEN json_extract(e.payload,'$.reply') END AS answer,
 e.kind='request.answered' AS decision
 FROM events e JOIN tasks t ON e.task_id=t.id JOIN topics o ON o.id=t.topic_id
 WHERE e.kind IN ('started','completed','failed','interrupted','request.answered','request.pending','message.steered','session.agent_switched','session.compact');
INSERT OR IGNORE INTO bot_items(id,at,kind,text,project,topic,task,data,answer,decision)
 SELECT id,at,kind,text,project,topic,task,data,answer,decision FROM bot_session_history
 WHERE NOT EXISTS (SELECT 1 FROM json_each(data,'$.interaction.questions') WHERE json_extract(value,'$.secret'))
 ORDER BY seq;
CREATE TRIGGER IF NOT EXISTS bot_session AFTER INSERT ON events
 WHEN NEW.task_id IS NOT NULL AND NEW.kind IN ('started','completed','failed','interrupted','request.answered','request.pending','message.steered','session.agent_switched','session.compact')
 BEGIN
 INSERT INTO bot_items(id,at,kind,text,project,topic,task,data,answer,decision)
 SELECT id,at,kind,text,project,topic,task,data,answer,decision FROM bot_session_history WHERE seq=NEW.id
 AND NOT EXISTS (SELECT 1 FROM json_each(data,'$.interaction.questions') WHERE json_extract(value,'$.secret'));
 END;
CREATE TRIGGER IF NOT EXISTS bot_project AFTER INSERT ON projects BEGIN
 INSERT INTO bot_items(kind,text,project) VALUES('project',NEW.name,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bot_project_name AFTER UPDATE OF name ON projects WHEN NEW.name<>OLD.name BEGIN
 INSERT INTO bot_items(kind,text,project) VALUES('rename',OLD.name||' → '||NEW.name,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bot_topic AFTER INSERT ON topics BEGIN
 INSERT INTO bot_items(kind,text,project,topic) VALUES('topic',NEW.title,NEW.project_id,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bot_topic_name AFTER UPDATE OF title ON topics WHEN NEW.title<>OLD.title BEGIN
 INSERT INTO bot_items(kind,text,project,topic) VALUES('rename',OLD.title||' → '||NEW.title,NEW.project_id,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bot_topic_archive AFTER UPDATE OF archived_at ON topics WHEN NEW.archived_at IS NOT OLD.archived_at BEGIN
 INSERT INTO bot_items(kind,text,project,topic) VALUES(iif(NEW.archived_at IS NULL,'restore','archive'),NEW.title,NEW.project_id,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS bot_race AFTER UPDATE OF decision ON races WHEN NEW.decision IS NOT NULL AND OLD.decision IS NULL BEGIN
 INSERT INTO bot_items(kind,text,project,topic,task,decision)
 SELECT 'race',o.title||' → '||coalesce(t.title,NEW.decision),o.project_id,o.id,t.id,1
 FROM topics o LEFT JOIN tasks t ON t.id=NEW.decision WHERE o.id=NEW.topic;
END;

-- Record transitions even with no browser connected. Only followed Topics need a status lookup.
CREATE TRIGGER IF NOT EXISTS bot_follow_status AFTER UPDATE OF status ON tasks
 WHEN NEW.status<>OLD.status AND EXISTS(SELECT 1 FROM bot_watches WHERE topic=NEW.topic_id) BEGIN
 UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=NEW.topic_id) WHERE topic=NEW.topic_id;
END;
CREATE TRIGGER IF NOT EXISTS bot_follow_start AFTER INSERT ON tasks WHEN EXISTS(SELECT 1 FROM bot_watches WHERE topic=NEW.topic_id) BEGIN
 UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=NEW.topic_id) WHERE topic=NEW.topic_id;
END;
CREATE TRIGGER IF NOT EXISTS bot_notice AFTER UPDATE OF status ON bot_watches
 WHEN NEW.status<>OLD.status AND NEW.status IN ('done','needs_you') BEGIN
 UPDATE bot_watches SET unread=1 WHERE topic=NEW.topic;
 INSERT INTO bot_items(kind,text,project,topic,data) SELECT 'notice',title,project_id,id,json_object('status',NEW.status) FROM topics WHERE id=NEW.topic;
END;
