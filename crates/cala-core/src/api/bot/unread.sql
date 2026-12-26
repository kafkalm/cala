-- Only delivered chat results enter the inbox. Streams and job progress never
-- insert a result. Keep IDs instead of a high-water mark: reading can skip rows.
CREATE TABLE IF NOT EXISTS bot_unread (
 item TEXT PRIMARY KEY REFERENCES bot_items(id) ON DELETE CASCADE
);
CREATE TRIGGER IF NOT EXISTS bot_delivery AFTER INSERT ON bot_items
 WHEN (NEW.kind='show' AND NEW.flow IS NOT NULL)
   OR (NEW.kind='notice' AND json_extract(NEW.data,'$.status')='done')
 BEGIN
 INSERT INTO bot_unread(item) VALUES(NEW.id);
END;

-- Pre-upgrade chat has no read history. Only carry over known unread notices.
INSERT OR IGNORE INTO bot_unread(item)
 SELECT b.id FROM bot_watches w JOIN bot_items b ON b.seq=(
   SELECT max(seq) FROM bot_items WHERE topic=w.topic AND kind IN ('follow','notice')
 ) WHERE w.unread AND b.kind='notice' AND json_extract(b.data,'$.status')='done';
PRAGMA user_version=18;
