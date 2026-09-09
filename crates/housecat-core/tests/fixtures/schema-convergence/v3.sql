-- Schema 3: historical_v2.sql carried forward by the pre-convergence ladder arms 3..=3
-- exactly as they read at integration e134fee, then dumped. Rows seeded at each rung.
PRAGMA foreign_keys=OFF;
CREATE TABLE clients (id TEXT PRIMARY KEY,name TEXT NOT NULL,email TEXT,notes TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),rate_per_word REAL,currency TEXT);
CREATE TABLE translation_memories (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,tm_type TEXT NOT NULL CHECK(tm_type IN ('master','project','reference')),source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),entry_count INTEGER NOT NULL DEFAULT 0,client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE translation_units (id TEXT PRIMARY KEY,tm_id TEXT NOT NULL,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,source TEXT NOT NULL,target TEXT NOT NULL,source_normalized TEXT NOT NULL,source_hash INTEGER NOT NULL,context_prev TEXT,context_next TEXT,context_prev_hash INTEGER,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),last_used_at TEXT,usage_count INTEGER NOT NULL DEFAULT 0,created_by TEXT,origin TEXT,quality INTEGER CHECK(quality IS NULL OR (quality >= 1 AND quality <= 5)),metadata TEXT,FOREIGN KEY(tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE);
CREATE TABLE glossaries (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),entry_count INTEGER NOT NULL DEFAULT 0,subject TEXT,client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE glossary_entries (id TEXT PRIMARY KEY,glossary_id TEXT NOT NULL,source_term TEXT NOT NULL,target_term TEXT NOT NULL,pos TEXT,status TEXT NOT NULL DEFAULT 'approved' CHECK(status IN ('approved','pending','deprecated','forbidden')),source_definition TEXT,target_definition TEXT,source_example TEXT,target_example TEXT,forbidden_terms TEXT,source_synonyms TEXT,target_synonyms TEXT,subject TEXT,notes TEXT,case_sensitive INTEGER NOT NULL DEFAULT 0,exact_match INTEGER NOT NULL DEFAULT 0,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),FOREIGN KEY(glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE);
CREATE TABLE voice_profiles (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,tone_keywords TEXT,formality INTEGER NOT NULL DEFAULT 3 CHECK(formality >= 1 AND formality <= 5),audience TEXT,style_guidelines TEXT,examples TEXT,preferred_terms TEXT,avoided_terms TEXT,grammatical_person TEXT,voice_preference TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE style_references (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,project_ids TEXT,tm_ids TEXT,max_examples INTEGER NOT NULL DEFAULT 5,created_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE project_tm_links (project_id TEXT NOT NULL,tm_id TEXT NOT NULL,priority INTEGER NOT NULL DEFAULT 0,read_only INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(project_id,tm_id),FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,FOREIGN KEY(tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE);
CREATE TABLE project_glossary_links (project_id TEXT NOT NULL,glossary_id TEXT NOT NULL,priority INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(project_id,glossary_id),FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,FOREIGN KEY(glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE);
CREATE TABLE mt_configs (id TEXT PRIMARY KEY,provider TEXT NOT NULL,api_key_encrypted TEXT,endpoint TEXT,model TEXT,enabled INTEGER NOT NULL DEFAULT 0,priority INTEGER NOT NULL DEFAULT 0,rate_limit INTEGER,settings TEXT);
CREATE VIRTUAL TABLE tu_fts USING fts5(source,target,content='translation_units',content_rowid='rowid');
CREATE TABLE projects (id TEXT PRIMARY KEY,name TEXT NOT NULL,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),path TEXT NOT NULL,settings TEXT NOT NULL,stats TEXT NOT NULL DEFAULT '{}',client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE project_files (id TEXT PRIMARY KEY,project_id TEXT NOT NULL,filename TEXT NOT NULL,format TEXT NOT NULL,relative_path TEXT NOT NULL,imported_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),stats TEXT NOT NULL DEFAULT '{}',FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE segments (id TEXT PRIMARY KEY,file_id TEXT NOT NULL,project_id TEXT NOT NULL,idx INTEGER NOT NULL,source TEXT NOT NULL,target TEXT NOT NULL DEFAULT '',status TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','translated','reviewed','approved','rejected')),locked INTEGER NOT NULL DEFAULT 0,staged INTEGER NOT NULL DEFAULT 0,match_info TEXT,notes TEXT,metadata TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),modified_by TEXT,FOREIGN KEY(file_id) REFERENCES project_files(id) ON DELETE CASCADE,FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE app_settings (key TEXT PRIMARY KEY,value TEXT NOT NULL,updated_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE schema_version (version INTEGER PRIMARY KEY,applied_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE character_cards (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    name TEXT NOT NULL,
    data TEXT NOT NULL,
    avatar_path TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);
CREATE TABLE project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, character_card_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);
CREATE TABLE character_card_revisions (
    card_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    data TEXT NOT NULL,
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    PRIMARY KEY (card_id, revision),
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);
CREATE TABLE speaker_card_links (
    project_id TEXT NOT NULL,
    speaker TEXT NOT NULL,
    card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, speaker),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);
CREATE TABLE rework_requests (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    card_id TEXT NOT NULL,
    card_revision INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'done', 'dismissed')),
    assignee TEXT NOT NULL DEFAULT 'unassigned' CHECK (assignee IN ('unassigned', 'human', 'ai')),
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    resolved_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);
CREATE INDEX idx_tm_langs ON translation_memories(source_lang,target_lang);
CREATE INDEX idx_tm_type ON translation_memories(tm_type);
CREATE INDEX idx_tm_client ON translation_memories(client_id);
CREATE INDEX idx_tu_tm ON translation_units(tm_id);
CREATE INDEX idx_tu_hash ON translation_units(source_hash);
CREATE INDEX idx_tu_context_hash ON translation_units(context_prev_hash);
CREATE INDEX idx_tu_langs ON translation_units(source_lang,target_lang);
CREATE INDEX idx_tu_source ON translation_units(source_normalized);
CREATE INDEX idx_glossary_langs ON glossaries(source_lang,target_lang);
CREATE INDEX idx_project_client ON projects(client_id);
CREATE INDEX idx_ge_glossary ON glossary_entries(glossary_id);
CREATE INDEX idx_ge_source ON glossary_entries(source_term);
CREATE INDEX idx_pf_project ON project_files(project_id);
CREATE INDEX idx_seg_file ON segments(file_id);
CREATE INDEX idx_seg_project ON segments(project_id);
CREATE INDEX idx_seg_status ON segments(status);
CREATE INDEX idx_seg_file_idx ON segments(file_id,idx);
CREATE INDEX idx_cards_project ON character_cards(project_id);
CREATE INDEX idx_rework_project ON rework_requests(project_id, status);
CREATE UNIQUE INDEX idx_rework_open
    ON rework_requests(segment_id, card_id) WHERE status IN ('pending', 'in_progress');
CREATE TRIGGER tu_fts_insert AFTER INSERT ON translation_units BEGIN INSERT INTO tu_fts(rowid,source,target) VALUES (NEW.rowid,NEW.source,NEW.target); END;
CREATE TRIGGER tu_fts_delete AFTER DELETE ON translation_units BEGIN INSERT INTO tu_fts(tu_fts,rowid,source,target) VALUES ('delete',OLD.rowid,OLD.source,OLD.target); END;
CREATE TRIGGER tu_fts_update AFTER UPDATE ON translation_units BEGIN INSERT INTO tu_fts(tu_fts,rowid,source,target) VALUES ('delete',OLD.rowid,OLD.source,OLD.target); INSERT INTO tu_fts(rowid,source,target) VALUES (NEW.rowid,NEW.source,NEW.target); END;
INSERT INTO "schema_version"("version","applied_at") VALUES (1,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (2,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (3,'2026-09-09 05:43:56');
INSERT INTO "clients"("id","name","email","notes","created_at","rate_per_word","currency") VALUES ('client-v2','Legacy client v2','legacy-v2@example.test','preserved','2026-09-09 05:43:56',NULL,NULL);
INSERT INTO "projects"("id","name","source_lang","target_lang","created_at","modified_at","path","settings","stats","client_id") VALUES ('project-v2','Historical v2','en','ja','2026-09-09 05:43:56','2026-09-09 05:43:56','/historical/v2','{"qa":false}','{"segments":1}','client-v2');
INSERT INTO "project_files"("id","project_id","filename","format","relative_path","imported_at","modified_at","stats") VALUES ('file-v2','project-v2','source.xlf','xliff','source.xlf','2026-09-09 05:43:56','2026-09-09 05:43:56','{"bytes":24}');
INSERT INTO "translation_memories"("id","name","description","tm_type","source_lang","target_lang","created_at","modified_at","entry_count","client_id") VALUES ('tm-v2','Legacy TM v2','preserved','project','en','ja','2026-09-09 05:43:56','2026-09-09 05:43:56',0,NULL);
INSERT INTO "glossaries"("id","name","description","source_lang","target_lang","created_at","modified_at","entry_count","subject","client_id") VALUES ('glossary-v2','Legacy glossary v2','preserved','en','ja','2026-09-09 05:43:56','2026-09-09 05:43:56',0,NULL,NULL);
INSERT INTO "translation_units"("id","tm_id","source_lang","target_lang","source","target","source_normalized","source_hash","context_prev","context_next","context_prev_hash","created_at","modified_at","last_used_at","usage_count","created_by","origin","quality","metadata") VALUES ('tu-v2','tm-v2','en','ja','Goodbye','さようなら','goodbye',22,NULL,NULL,NULL,'2026-09-09 05:43:56','2026-09-09 05:43:56',NULL,0,NULL,'legacy-v2',5,'{"legacy":true}');
INSERT INTO "glossary_entries"("id","glossary_id","source_term","target_term","pos","status","source_definition","target_definition","source_example","target_example","forbidden_terms","source_synonyms","target_synonyms","subject","notes","case_sensitive","exact_match","created_at","modified_at") VALUES ('entry-v2','glossary-v2','dog','犬','noun','approved',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'legacy entry v2',0,0,'2026-09-09 05:43:56','2026-09-09 05:43:56');
INSERT INTO "voice_profiles"("id","name","description","tone_keywords","formality","audience","style_guidelines","examples","preferred_terms","avoided_terms","grammatical_person","voice_preference","created_at","modified_at") VALUES ('voice-v2','Legacy voice v2','preserved','direct,clear',2,'players',NULL,NULL,NULL,NULL,NULL,NULL,'2026-09-09 05:43:56','2026-09-09 05:43:56');
INSERT INTO "style_references"("id","name","description","project_ids","tm_ids","max_examples","created_at") VALUES ('style-v2','Legacy style v2','preserved','["project-v2"]','["tm-v2"]',6,'2026-09-09 05:43:56');
INSERT INTO "project_tm_links"("project_id","tm_id","priority","read_only") VALUES ('project-v2','tm-v2',1,0);
INSERT INTO "project_glossary_links"("project_id","glossary_id","priority") VALUES ('project-v2','glossary-v2',1);
INSERT INTO "mt_configs"("id","provider","api_key_encrypted","endpoint","model","enabled","priority","rate_limit","settings") VALUES ('mt-v2','legacy-provider-v2',NULL,'https://legacy-v2.test','legacy-model-v2',1,2,NULL,'{"legacy":true}');
INSERT INTO "segments"("id","file_id","project_id","idx","source","target","status","locked","staged","match_info","notes","metadata","created_at","modified_at","modified_by") VALUES ('segment-v2','file-v2','project-v2',0,'Goodbye','さようなら','approved',0,1,'{"score":99}','["v2"]','{"origin":"tm"}','2026-09-09 05:43:56','2026-09-09 05:43:56','fixture');
INSERT INTO "app_settings"("key","value","updated_at") VALUES ('historical-sentinel','keep-v2','2026-09-09 05:43:56');
INSERT INTO "character_cards"("id","project_id","name","data","avatar_path","revision","created_at","modified_at") VALUES ('card-v3','project-v2','Hero','{"name":"Hero"}',NULL,1,'2026-09-09T05:43:56Z','2026-09-09T05:43:56Z');
INSERT INTO "project_character_cards"("project_id","character_card_id") VALUES ('project-v2','card-v3');
INSERT INTO "character_card_revisions"("card_id","revision","data","note","created_at") VALUES ('card-v3',1,'{"name":"Hero"}','initial','2026-09-09T05:43:56Z');
INSERT INTO "speaker_card_links"("project_id","speaker","card_id") VALUES ('project-v2','Hero','card-v3');
INSERT INTO "rework_requests"("id","project_id","segment_id","card_id","card_revision","status","assignee","note","created_at","resolved_at") VALUES ('rework-v3','project-v2','segment-v2','card-v3',1,'pending','unassigned','tone','2026-09-09T05:43:56Z',NULL);
