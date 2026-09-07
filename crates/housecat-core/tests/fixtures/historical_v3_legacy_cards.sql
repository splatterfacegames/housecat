-- A real v3 database from the pre-project character-card lineage.  Its
-- schema_version is current, but character_cards still needs reconstruction.
PRAGMA foreign_keys=ON;
CREATE TABLE schema_version (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);
INSERT INTO schema_version(version) VALUES (3);

CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
    path TEXT NOT NULL,
    settings TEXT NOT NULL,
    stats TEXT NOT NULL DEFAULT '{}',
    client_id TEXT
);
INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats)
    VALUES ('project-v3','Historical v3','en','ja','/historical/v3','{}','{}');

CREATE TABLE character_cards (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    voice_profile TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
INSERT INTO character_cards(id,name,voice_profile,created_at,updated_at)
    VALUES ('card-v3','Hero','calm and precise','2020-01-01','2020-02-02');

CREATE TABLE project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY(project_id,character_card_id),
    FOREIGN KEY(project_id) REFERENCES projects(id),
    FOREIGN KEY(character_card_id) REFERENCES character_cards(id)
);
INSERT INTO project_character_cards(project_id,character_card_id)
    VALUES ('project-v3','card-v3');

CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO app_settings(key,value) VALUES ('legacy-v3-sentinel','untouched');
