-- Workspace-only state a project archive can never carry (packet L14-06,
-- deliverable 3): an unknown user table with unclassified ownership, an
-- encrypted provider credential that must survive as bytes without being
-- enabled, and application settings.
CREATE TABLE plugin_scratch (
    id INTEGER PRIMARY KEY,
    payload BLOB NOT NULL,
    note TEXT
);
INSERT INTO plugin_scratch (id, payload, note) VALUES (1, X'DEADBEEF00', 'kept as bytes');
INSERT INTO plugin_scratch (id, payload, note) VALUES (2, X'', NULL);

INSERT INTO mt_configs (id, provider, api_key_encrypted, endpoint, model, enabled, priority, rate_limit, settings)
VALUES ('mt-deepl', 'deepl', 'v1:6fcd3a1b:ciphertext-bytes-not-a-real-key', 'https://api.deepl.com', NULL, 0, 1, NULL, '{"formality":"more"}');

INSERT INTO app_settings (key, value, updated_at) VALUES ('ui.theme', 'dark', '2026-09-01T00:00:00Z');
