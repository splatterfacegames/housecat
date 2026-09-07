-- A canonical current-schema v3 database.  Startup must not create a
-- migration backup when this shape needs no compatibility repair.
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
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    path TEXT NOT NULL,
    settings TEXT NOT NULL,
    stats TEXT NOT NULL DEFAULT '{}',
    client_id TEXT,
    FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
);
CREATE TABLE clients (id TEXT PRIMARY KEY, name TEXT NOT NULL);
INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats)
    VALUES ('project-v3','Canonical v3','en','ja','/canonical/v3','{}','{}');

CREATE TABLE character_cards (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    name TEXT NOT NULL,
    data TEXT NOT NULL,
    avatar_path TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE
);
INSERT INTO character_cards(id,project_id,name,data)
    VALUES ('card-v3','project-v3','Hero','{"name":"Hero","description":"calm"}');

CREATE TABLE project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY(project_id,character_card_id),
    FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);
INSERT INTO project_character_cards(project_id,character_card_id)
    VALUES ('project-v3','card-v3');
