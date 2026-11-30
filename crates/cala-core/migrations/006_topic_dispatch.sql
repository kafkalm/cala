BEGIN IMMEDIATE;
ALTER TABLE delegations RENAME TO legacy_delegations;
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
INSERT INTO delegations SELECT parent_id,request_id,child_id,instructions,rework,state,result
FROM legacy_delegations ORDER BY rowid;
DROP TABLE legacy_delegations;
DROP TABLE task_children;
CREATE UNIQUE INDEX one_open_delegation ON delegations(task_id) WHERE state IN ('pending','running');
CREATE INDEX delegation_origin ON delegations(task_id, rework);
COMMIT;
