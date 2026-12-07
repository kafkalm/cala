CREATE TABLE IF NOT EXISTS topic_links (
 id TEXT PRIMARY KEY,
 topic_id TEXT NOT NULL REFERENCES topics(id),
 platform TEXT NOT NULL,
 label TEXT NOT NULL,
 url TEXT,
 target_key TEXT NOT NULL,
 excerpt TEXT,
 origin TEXT NOT NULL DEFAULT 'manual',
 added_at INTEGER NOT NULL DEFAULT (unixepoch()*1000),
 UNIQUE(topic_id,target_key)
);
CREATE INDEX IF NOT EXISTS topic_links_topic ON topic_links(topic_id);
CREATE INDEX IF NOT EXISTS radar_evidence_finding ON radar_evidence(finding);
CREATE VIEW IF NOT EXISTS topic_source_items AS
 SELECT f.topic_id, 'radar:'||e.rowid AS item_id,
 CASE WHEN e.url IS NOT NULL THEN 'url:'||CASE WHEN s.kind='github' AND instr(e.url,'#')>0 THEN substr(e.url,1,instr(e.url,'#')-1) ELSE e.url END
 ELSE json_array(s.kind,s.account,s.target,e.external_id) END AS target_key,
 s.kind AS platform,s.target AS label,e.url,coalesce(e.received_at,0) AS added_at,0 AS removable
 FROM radar_evidence e JOIN radar_sources s ON s.id=e.source JOIN radar_findings f ON f.id=e.finding WHERE f.topic_id IS NOT NULL
 UNION ALL SELECT topic_id,'link:'||id,target_key,platform,label,url,added_at,origin='manual' FROM topic_links;
CREATE VIEW IF NOT EXISTS topic_source_groups AS
 SELECT topic_id,target_key,min(printf('%020d',added_at)||item_id) AS position,count(*) AS evidence_count
 FROM topic_source_items GROUP BY topic_id,target_key;
