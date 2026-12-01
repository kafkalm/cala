-- One-time import for databases created before Cala tracked migrations.
-- Migration 009 is replayed so a Host interrupted before its identity was seeded
-- can finish the INSERT OR IGNORE while keeping any existing identity.
SELECT 1 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='requests')
UNION ALL SELECT 2 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='feishu_bindings')
UNION ALL SELECT 3 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='feishu_binding_accounts')
UNION ALL SELECT 4 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='project_orchestrators')
UNION ALL SELECT 5 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='one_open_delegation')
UNION ALL SELECT 6 WHERE EXISTS (SELECT 1 FROM pragma_table_info('delegations') WHERE name='commander_id')
UNION ALL SELECT 7 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='session_history_by_task')
UNION ALL SELECT 8 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='paired_devices')
UNION ALL SELECT 10 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='peer_operations')
UNION ALL SELECT 11 WHERE EXISTS (SELECT 1 FROM pragma_table_info('topics') WHERE name='entry_task_id')
UNION ALL SELECT 12 WHERE EXISTS (SELECT 1 FROM pragma_table_info('spaces') WHERE name='feishu_connections')
UNION ALL SELECT 13 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='radar_evidence_finding')
UNION ALL SELECT 14 WHERE EXISTS (SELECT 1 FROM pragma_table_info('sessions') WHERE name='active_turn_id')
UNION ALL SELECT 15 WHERE EXISTS (SELECT 1 FROM pragma_table_info('sessions') WHERE name='provider_name')
UNION ALL SELECT 16 WHERE EXISTS (SELECT 1 FROM pragma_table_info('projects') WHERE name='default_model')
UNION ALL SELECT 17 WHERE EXISTS (SELECT 1 FROM pragma_table_info('spaces') WHERE name='icon')
UNION ALL SELECT 18 WHERE EXISTS (SELECT 1 FROM pragma_table_info('project_radars') WHERE name='generation')
UNION ALL SELECT 19 WHERE EXISTS (SELECT 1 FROM pragma_table_info('radar_sources') WHERE name='removed')
UNION ALL SELECT 21 WHERE EXISTS (SELECT 1 FROM pragma_table_info('sessions') WHERE name='reviewer')
UNION ALL SELECT 23 WHERE EXISTS (SELECT 1 FROM sqlite_schema WHERE name='model_connections');
