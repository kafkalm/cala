-- An independent input owns its outputs, even when another input is already
-- queued on this thread. A delegate starts with its parent's request ID.
ALTER TABLE bot_items ADD COLUMN anchor TEXT;
ALTER TABLE bot_operations ADD COLUMN anchor TEXT;

CREATE VIEW bot_current AS
SELECT f.id AS flow, i.id AS input, i.seq, coalesce(json_extract(i.data,'$.anchor'),i.id) AS anchor,
    json_extract(f.settings,'$.space') AS space,
    CASE WHEN json_extract(f.settings,'$.channel') IS NOT NULL THEN json_extract(f.settings,'$.origin')
         WHEN json_extract(f.settings,'$.feishu') IS NOT NULL THEN json_array('feishu','default',json_extract(f.settings,'$.feishu.conversation'))
         ELSE json_array('cala') END AS address
FROM bot_flows f JOIN bot_items i ON i.seq=(
    SELECT seq FROM bot_items WHERE flow=f.id AND kind IN ('user','assignment')
    AND (json_extract(data,'$.dispatch') IS NULL OR json_extract(data,'$.forward') IS NOT NULL)
    ORDER BY seq DESC LIMIT 1
);

CREATE TRIGGER bot_output_owner AFTER INSERT ON bot_items
WHEN NEW.flow IS NOT NULL AND NEW.kind IN ('show','ask','file','error')
BEGIN
    UPDATE bot_items SET anchor=(SELECT anchor FROM bot_current WHERE flow=NEW.flow) WHERE seq=NEW.seq;
END;
