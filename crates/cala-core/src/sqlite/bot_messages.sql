-- Convert the stored v22 component trees once. Leave the searchable text,
-- original IDs, pending answers and single-use approval signatures in place.
UPDATE bot_items AS b
SET data = json_patch('{}', json_object(
    'interaction', json_extract(b.data,'$.createSurface.dataModel.question.interaction'),
    'submit', json_extract(b.data,'$.createSurface.dataModel.submit'),
    'provider', json_extract(b.data,'$.provider'),
    'prompt', coalesce((
        SELECT group_concat(json_extract(value,'$.text'),char(10)||char(10))
        FROM json_each(b.data,'$.createSurface.components')
        WHERE json_extract(value,'$.component')='Text'
    ),''),
    'links', (
        SELECT json_group_array(json_object('label',json_extract(value,'$.label'),
            'target',json_extract(value,'$.action.event.context')))
        FROM json_each(b.data,'$.createSurface.components')
        WHERE json_extract(value,'$.action.event.name')='reveal'
    )
))
WHERE kind IN ('show','ask') AND json_type(data,'$.createSurface')='object';
PRAGMA user_version=23;
