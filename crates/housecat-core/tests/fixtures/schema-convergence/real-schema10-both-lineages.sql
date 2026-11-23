-- The user's real database shape: schema 10 reached by opening the burned v5 lineage with the
-- pre-convergence build (e134fee), so character_cards_legacy and project_character_cards_legacy
-- sit beside the current card tables, and restore_journal carries its publication columns.
PRAGMA foreign_keys=OFF;
CREATE TABLE clients (id TEXT PRIMARY KEY,name TEXT NOT NULL,email TEXT,notes TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),rate_per_word REAL,currency TEXT);
CREATE TABLE translation_memories (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,tm_type TEXT NOT NULL CHECK(tm_type IN ('master','project','reference')),source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),entry_count INTEGER NOT NULL DEFAULT 0,client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE translation_units (id TEXT PRIMARY KEY,tm_id TEXT NOT NULL,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,source TEXT NOT NULL,target TEXT NOT NULL,source_normalized TEXT NOT NULL,source_hash INTEGER NOT NULL,context_prev TEXT,context_next TEXT,context_prev_hash INTEGER,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),last_used_at TEXT,usage_count INTEGER NOT NULL DEFAULT 0,created_by TEXT,origin TEXT,quality INTEGER CHECK(quality IS NULL OR (quality >= 1 AND quality <= 5)),metadata TEXT, voice_character_key TEXT, voice_phase_key TEXT,FOREIGN KEY(tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE);
CREATE TABLE glossaries (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),entry_count INTEGER NOT NULL DEFAULT 0,subject TEXT,client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE glossary_entries (id TEXT PRIMARY KEY,glossary_id TEXT NOT NULL,source_term TEXT NOT NULL,target_term TEXT NOT NULL,pos TEXT,status TEXT NOT NULL DEFAULT 'approved' CHECK(status IN ('approved','pending','deprecated','forbidden')),source_definition TEXT,target_definition TEXT,source_example TEXT,target_example TEXT,forbidden_terms TEXT,source_synonyms TEXT,target_synonyms TEXT,subject TEXT,notes TEXT,case_sensitive INTEGER NOT NULL DEFAULT 0,exact_match INTEGER NOT NULL DEFAULT 0,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),FOREIGN KEY(glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE);
CREATE TABLE voice_profiles (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,tone_keywords TEXT,formality INTEGER NOT NULL DEFAULT 3 CHECK(formality >= 1 AND formality <= 5),audience TEXT,style_guidelines TEXT,examples TEXT,preferred_terms TEXT,avoided_terms TEXT,grammatical_person TEXT,voice_preference TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE style_references (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,project_ids TEXT,tm_ids TEXT,max_examples INTEGER NOT NULL DEFAULT 5,created_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE project_tm_links (project_id TEXT NOT NULL,tm_id TEXT NOT NULL,priority INTEGER NOT NULL DEFAULT 0,read_only INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(project_id,tm_id),FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,FOREIGN KEY(tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE);
CREATE TABLE project_glossary_links (project_id TEXT NOT NULL,glossary_id TEXT NOT NULL,priority INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(project_id,glossary_id),FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,FOREIGN KEY(glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE);
CREATE TABLE mt_configs (id TEXT PRIMARY KEY,provider TEXT NOT NULL,api_key_encrypted TEXT,endpoint TEXT,model TEXT,enabled INTEGER NOT NULL DEFAULT 0,priority INTEGER NOT NULL DEFAULT 0,rate_limit INTEGER,settings TEXT);
CREATE VIRTUAL TABLE tu_fts USING fts5(source,target,content='translation_units',content_rowid='rowid');
CREATE TABLE project_files (id TEXT PRIMARY KEY,project_id TEXT NOT NULL,filename TEXT NOT NULL,format TEXT NOT NULL,relative_path TEXT NOT NULL,imported_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),stats TEXT NOT NULL DEFAULT '{}', metadata TEXT NOT NULL DEFAULT '{}',FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE segments (id TEXT PRIMARY KEY,file_id TEXT NOT NULL,project_id TEXT NOT NULL,idx INTEGER NOT NULL,source TEXT NOT NULL,target TEXT NOT NULL DEFAULT '',status TEXT NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','translated','reviewed','approved','rejected')),locked INTEGER NOT NULL DEFAULT 0,staged INTEGER NOT NULL DEFAULT 0,match_info TEXT,notes TEXT,metadata TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),modified_by TEXT, speaker_raw TEXT, speaker_id TEXT REFERENCES characters(id) ON DELETE SET NULL, speaker_source TEXT, phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL, phase_source TEXT, edit_revision INTEGER NOT NULL DEFAULT 0, target_present INTEGER NOT NULL DEFAULT 0
                 CHECK (target_present IN (0, 1)),FOREIGN KEY(file_id) REFERENCES project_files(id) ON DELETE CASCADE,FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE app_settings (key TEXT PRIMARY KEY,value TEXT NOT NULL,updated_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE schema_version (version INTEGER PRIMARY KEY,applied_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, created_at TEXT NOT NULL, modified_at TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
CREATE TABLE "character_cards_legacy"(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE "project_character_cards_legacy"(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id,character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES "character_cards_legacy"(id));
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
CREATE TABLE restore_journal (
    restore_id TEXT PRIMARY KEY,
    token TEXT NOT NULL,
    project_id TEXT NOT NULL,
    destination TEXT NOT NULL,
    row_ids TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending',
    publish_path TEXT,
    publish_state TEXT NOT NULL DEFAULT 'not_started'
);
CREATE TABLE characters (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,          -- portable slug, e.g. "tokimeki-4/miyako"
    name TEXT NOT NULL,
    series TEXT,
    description TEXT,
    is_placeholder INTEGER NOT NULL DEFAULT 0,   -- "???", "Voice", "Crowd"
    default_phase_id TEXT,             -- no FK: avoids a circular FK with character_phases
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE character_phases (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL,
    key TEXT NOT NULL,                 -- unique per character, e.g. "p3-yandere"
    phase_index INTEGER NOT NULL,      -- narrative order, 0-based
    name TEXT NOT NULL,
    description TEXT,
    card_format TEXT,                  -- 'sillytavern_v2' | 'sillytavern_v3' | 'housecat'
    card_json TEXT,                    -- raw imported card, verbatim, never rewritten
    voice_spec TEXT,                   -- JSON distilled spec used for prompting
    example_segment_ids TEXT NOT NULL DEFAULT '[]',
    legacy_file_id TEXT,               -- short id from .housecat/characters, for remapping
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (character_id, key),
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE
);
CREATE TABLE character_aliases (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL,
    project_id TEXT,                   -- NULL = applies in every project
    alias TEXT NOT NULL,               -- raw as authored
    alias_normalized TEXT NOT NULL,    -- NFC + lowercase + whitespace-collapsed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);
CREATE TABLE project_characters (
    project_id TEXT NOT NULL,
    character_id TEXT NOT NULL,
    default_phase_id TEXT,
    PRIMARY KEY (project_id, character_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (default_phase_id) REFERENCES character_phases(id) ON DELETE SET NULL
);
CREATE TABLE character_phase_boundaries (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    file_id TEXT NOT NULL,
    character_id TEXT NOT NULL,
    phase_id TEXT NOT NULL,
    from_idx INTEGER NOT NULL,         -- segment ordinal within file
    from_segment_id TEXT,              -- anchor at authoring time; may dangle after reimport
    note TEXT,                         -- why; the audit trail
    decided_by TEXT NOT NULL DEFAULT 'human' CHECK (decided_by IN ('human','agent')),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (file_id, character_id, from_idx),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (phase_id) REFERENCES character_phases(id) ON DELETE CASCADE
);
CREATE TABLE translation_prompts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    model_target TEXT, -- optional: target model/provider (e.g., "gpt-4", "ollama:llama3")
    system_prompt TEXT NOT NULL,
    user_template TEXT NOT NULL, -- placeholders: {source}, {target}, {character}, {context_before}, {context_after}
    character_card_ids TEXT NOT NULL DEFAULT '[]', -- JSON array of character card UUIDs
    parent_id TEXT, -- links to previous version
    is_deleted INTEGER NOT NULL DEFAULT 0, -- soft delete flag
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (parent_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);
CREATE TABLE segment_revisions (
    id TEXT PRIMARY KEY,
    segment_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    target_text TEXT NOT NULL,
    target_present INTEGER NOT NULL DEFAULT 0 CHECK (target_present IN (0, 1)),
    source_type TEXT NOT NULL CHECK (source_type IN ('human', 'mt', 'refinement', 'import')),
    character_card_id TEXT,
    prompt_id TEXT,
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    created_by TEXT,
    operation_id TEXT,
    edit_revision INTEGER,
    CHECK (typeof(target_text) = 'text' AND (target_present = 1 OR target_text = '')),
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL,
    FOREIGN KEY (prompt_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);
CREATE TABLE operations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    outcome_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    committed_at TEXT NOT NULL
);
CREATE TABLE operation_changes (
    operation_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    before_revision INTEGER CHECK (before_revision IS NULL OR before_revision >= 0),
    after_revision INTEGER CHECK (after_revision IS NULL OR after_revision >= 0),
    before_json TEXT,
    after_json TEXT,
    PRIMARY KEY (operation_id, ordinal),
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);
CREATE TABLE edit_drafts (
    client_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL CHECK (base_revision >= 0),
    generation INTEGER NOT NULL CHECK (generation >= 0),
    latest_target TEXT NOT NULL,
    latest_target_present INTEGER NOT NULL DEFAULT 0 CHECK (latest_target_present IN (0, 1)),
    pending_operation_id TEXT,
    pending_generation INTEGER CHECK (
        pending_generation IS NULL OR pending_generation >= 0
    ),
    pending_request_json TEXT,
    state TEXT NOT NULL CHECK (
        state IN ('dirty', 'pending', 'failed', 'conflict')
    ),
    error_code TEXT,
    updated_at TEXT NOT NULL,
    CHECK (typeof(latest_target) = 'text' AND (latest_target_present = 1 OR latest_target = '')),
    PRIMARY KEY (client_id, segment_id)
);
CREATE TABLE operation_dispatches (
    operation_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'completed')),
    created_at TEXT NOT NULL,
    completed_at TEXT,
    acknowledged_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CHECK ((state = 'pending' AND completed_at IS NULL) OR
           (state = 'completed' AND completed_at IS NOT NULL)),
    CHECK (acknowledged_at IS NULL OR state = 'completed')
);
CREATE TABLE operation_dispatch_legacy (
    operation_id TEXT PRIMARY KEY,
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);
CREATE TABLE operation_dispatch_meta (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    installed_schema INTEGER NOT NULL CHECK (installed_schema = 9)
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
CREATE INDEX idx_project_client ON projects(client_id);
CREATE INDEX idx_project_character_cards_card
    ON project_character_cards(character_card_id);
CREATE INDEX idx_char_name ON characters(name);
CREATE INDEX idx_char_series ON characters(series);
CREATE INDEX idx_cp_character ON character_phases(character_id, phase_index);
CREATE INDEX idx_cp_legacy ON character_phases(legacy_file_id);
CREATE UNIQUE INDEX idx_ca_unique
    ON character_aliases(IFNULL(project_id, ''), alias_normalized);
CREATE INDEX idx_ca_character ON character_aliases(character_id);
CREATE INDEX idx_cpb_file ON character_phase_boundaries(file_id, character_id, from_idx);
CREATE INDEX idx_cpb_project ON character_phase_boundaries(project_id);
CREATE INDEX idx_tp_name ON translation_prompts(name);
CREATE INDEX idx_tp_model_target ON translation_prompts(model_target);
CREATE INDEX idx_tp_parent ON translation_prompts(parent_id);
CREATE INDEX idx_tp_name_version ON translation_prompts(name, version);
CREATE INDEX idx_tp_deleted ON translation_prompts(is_deleted);
CREATE INDEX idx_operation_changes_entity
    ON operation_changes(entity_kind, entity_id);
CREATE INDEX idx_edit_drafts_project ON edit_drafts(project_id);
CREATE INDEX idx_operation_dispatches_recovery
    ON operation_dispatches(project_id, actor_id, acknowledged_at, created_at, operation_id);
CREATE INDEX idx_seg_speaker ON segments(speaker_id);
CREATE INDEX idx_seg_phase ON segments(phase_id);
CREATE INDEX idx_seg_unattributed ON segments(project_id, speaker_raw);
CREATE INDEX idx_tu_voice ON translation_units(voice_character_key, voice_phase_key);
CREATE INDEX idx_tu_hash_voice
                    ON translation_units(source_hash, voice_character_key, voice_phase_key);
CREATE INDEX idx_sr_segment ON segment_revisions(segment_id);
CREATE UNIQUE INDEX idx_sr_segment_version_unique
    ON segment_revisions(segment_id, version);
CREATE INDEX idx_sr_character_card ON segment_revisions(character_card_id);
CREATE INDEX idx_sr_prompt ON segment_revisions(prompt_id);
CREATE INDEX idx_sr_source_type ON segment_revisions(source_type);
CREATE INDEX idx_sr_operation ON segment_revisions(operation_id);
CREATE TRIGGER tu_fts_insert AFTER INSERT ON translation_units BEGIN INSERT INTO tu_fts(rowid,source,target) VALUES (NEW.rowid,NEW.source,NEW.target); END;
CREATE TRIGGER tu_fts_delete AFTER DELETE ON translation_units BEGIN INSERT INTO tu_fts(tu_fts,rowid,source,target) VALUES ('delete',OLD.rowid,OLD.source,OLD.target); END;
CREATE TRIGGER tu_fts_update AFTER UPDATE ON translation_units BEGIN INSERT INTO tu_fts(tu_fts,rowid,source,target) VALUES ('delete',OLD.rowid,OLD.source,OLD.target); INSERT INTO tu_fts(rowid,source,target) VALUES (NEW.rowid,NEW.source,NEW.target); END;
CREATE TRIGGER validate_segments_target_presence_insert
         BEFORE INSERT ON segments
         WHEN typeof(NEW.target) <> 'text'
           OR typeof(NEW.target_present) <> 'integer'
           OR NEW.target_present NOT IN (0, 1)
           OR (NEW.target_present = 0 AND NEW.target <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid segments target presence'); END;
CREATE TRIGGER validate_segments_target_presence_update
         BEFORE UPDATE OF target, target_present ON segments
         WHEN typeof(NEW.target) <> 'text'
           OR typeof(NEW.target_present) <> 'integer'
           OR NEW.target_present NOT IN (0, 1)
           OR (NEW.target_present = 0 AND NEW.target <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid segments target presence'); END;
CREATE TRIGGER validate_segment_revisions_target_presence_insert
         BEFORE INSERT ON segment_revisions
         WHEN typeof(NEW.target_text) <> 'text'
           OR typeof(NEW.target_present) <> 'integer'
           OR NEW.target_present NOT IN (0, 1)
           OR (NEW.target_present = 0 AND NEW.target_text <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid segment revision target presence'); END;
CREATE TRIGGER validate_segment_revisions_target_presence_update
         BEFORE UPDATE OF target_text, target_present ON segment_revisions
         WHEN typeof(NEW.target_text) <> 'text'
           OR typeof(NEW.target_present) <> 'integer'
           OR NEW.target_present NOT IN (0, 1)
           OR (NEW.target_present = 0 AND NEW.target_text <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid segment revision target presence'); END;
CREATE TRIGGER validate_edit_drafts_target_presence_insert
         BEFORE INSERT ON edit_drafts
         WHEN typeof(NEW.latest_target) <> 'text'
           OR typeof(NEW.latest_target_present) <> 'integer'
           OR NEW.latest_target_present NOT IN (0, 1)
           OR (NEW.latest_target_present = 0 AND NEW.latest_target <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid edit draft target presence'); END;
CREATE TRIGGER validate_edit_drafts_target_presence_update
         BEFORE UPDATE OF latest_target, latest_target_present ON edit_drafts
         WHEN typeof(NEW.latest_target) <> 'text'
           OR typeof(NEW.latest_target_present) <> 'integer'
           OR NEW.latest_target_present NOT IN (0, 1)
           OR (NEW.latest_target_present = 0 AND NEW.latest_target <> '')
         BEGIN SELECT RAISE(ABORT, 'invalid edit draft target presence'); END;
INSERT INTO "schema_version"("version","applied_at") VALUES (1,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (2,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (3,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (4,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (5,'2026-09-09 05:43:56');
INSERT INTO "schema_version"("version","applied_at") VALUES (6,'2026-09-09 05:43:57');
INSERT INTO "schema_version"("version","applied_at") VALUES (7,'2026-09-09 05:43:57');
INSERT INTO "schema_version"("version","applied_at") VALUES (8,'2026-09-09 05:43:57');
INSERT INTO "schema_version"("version","applied_at") VALUES (9,'2026-09-09 05:43:57');
INSERT INTO "schema_version"("version","applied_at") VALUES (10,'2026-09-09 05:43:57');
INSERT INTO "clients"("id","name","email","notes","created_at","rate_per_word","currency") VALUES ('client-v2','Legacy client v2','legacy-v2@example.test','preserved','2026-09-09 05:43:56',NULL,NULL);
INSERT INTO "projects"("id","name","source_lang","target_lang","created_at","modified_at","path","settings","stats","client_id") VALUES ('project-v2','Historical v2','en','ja','2020','2020','/historical/v2','{"qa":false}','{"segments":1}','client-v2');
INSERT INTO "projects"("id","name","source_lang","target_lang","created_at","modified_at","path","settings","stats","client_id") VALUES ('00000000-0000-0000-0000-000000000001','Recovered character cards (unassigned)','und','und','1970-01-01T00:00:00Z','1970-01-01T00:00:00Z','','{"housecat_orphan":true}','{}',NULL);
INSERT INTO "project_files"("id","project_id","filename","format","relative_path","imported_at","modified_at","stats","metadata") VALUES ('file-v2','project-v2','source.xlf','xliff','source.xlf','2026-09-09 05:43:56','2026-09-09 05:43:56','{"bytes":24}','{}');
INSERT INTO "translation_memories"("id","name","description","tm_type","source_lang","target_lang","created_at","modified_at","entry_count","client_id") VALUES ('tm-v2','Legacy TM v2','preserved','project','en','ja','2026-09-09 05:43:56','2026-09-09 05:43:56',0,NULL);
INSERT INTO "glossaries"("id","name","description","source_lang","target_lang","created_at","modified_at","entry_count","subject","client_id") VALUES ('glossary-v2','Legacy glossary v2','preserved','en','ja','2026-09-09 05:43:56','2026-09-09 05:43:56',0,NULL,NULL);
INSERT INTO "characters"("id","key","name","series","description","is_placeholder","default_phase_id","notes","created_at","updated_at") VALUES ('char-v6','fixture/hero','Hero','Fixture',NULL,0,'phase-v6',NULL,'2026-09-09 05:43:57','2026-09-09 05:43:57');
INSERT INTO "character_phases"("id","character_id","key","phase_index","name","description","card_format","card_json","voice_spec","example_segment_ids","legacy_file_id","created_at","updated_at") VALUES ('phase-v6','char-v6','p0',0,'Opening',NULL,NULL,NULL,NULL,'[]',NULL,'2026-09-09 05:43:57','2026-09-09 05:43:57');
INSERT INTO "translation_units"("id","tm_id","source_lang","target_lang","source","target","source_normalized","source_hash","context_prev","context_next","context_prev_hash","created_at","modified_at","last_used_at","usage_count","created_by","origin","quality","metadata","voice_character_key","voice_phase_key") VALUES ('tu-v2','tm-v2','en','ja','Goodbye','さようなら','goodbye',22,NULL,NULL,NULL,'2026-09-09 05:43:56','2026-09-09 05:43:56',NULL,0,NULL,'legacy-v2',5,'{"legacy":true}','fixture/hero','p0');
INSERT INTO "glossary_entries"("id","glossary_id","source_term","target_term","pos","status","source_definition","target_definition","source_example","target_example","forbidden_terms","source_synonyms","target_synonyms","subject","notes","case_sensitive","exact_match","created_at","modified_at") VALUES ('entry-v2','glossary-v2','dog','犬','noun','approved',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'legacy entry v2',0,0,'2026-09-09 05:43:56','2026-09-09 05:43:56');
INSERT INTO "voice_profiles"("id","name","description","tone_keywords","formality","audience","style_guidelines","examples","preferred_terms","avoided_terms","grammatical_person","voice_preference","created_at","modified_at") VALUES ('voice-v2','Legacy voice v2','preserved','direct,clear',2,'players',NULL,NULL,NULL,NULL,NULL,NULL,'2026-09-09 05:43:56','2026-09-09 05:43:56');
INSERT INTO "style_references"("id","name","description","project_ids","tm_ids","max_examples","created_at") VALUES ('style-v2','Legacy style v2','preserved','["project-v2"]','["tm-v2"]',6,'2026-09-09 05:43:56');
INSERT INTO "project_tm_links"("project_id","tm_id","priority","read_only") VALUES ('project-v2','tm-v2',1,0);
INSERT INTO "project_glossary_links"("project_id","glossary_id","priority") VALUES ('project-v2','glossary-v2',1);
INSERT INTO "mt_configs"("id","provider","api_key_encrypted","endpoint","model","enabled","priority","rate_limit","settings") VALUES ('mt-v2','legacy-provider-v2',NULL,'https://legacy-v2.test','legacy-model-v2',1,2,NULL,'{"legacy":true}');
INSERT INTO "segments"("id","file_id","project_id","idx","source","target","status","locked","staged","match_info","notes","metadata","created_at","modified_at","modified_by","speaker_raw","speaker_id","speaker_source","phase_id","phase_source","edit_revision","target_present") VALUES ('segment-v2','file-v2','project-v2',0,'Goodbye','さようなら','approved',0,1,'{"score":99}','["v2"]','{"origin":"tm"}','2026-09-09 05:43:56','2026-09-09 05:43:56','fixture','Hero','char-v6','alias','phase-v6','boundary',1,1);
INSERT INTO "app_settings"("key","value","updated_at") VALUES ('historical-sentinel','keep-v2','2026-09-09 05:43:56');
INSERT INTO "character_cards_legacy"("id","name","voice_profile","created_at","updated_at") VALUES ('card-v5','Hero','calm','2020','2021');
INSERT INTO "character_cards_legacy"("id","name","voice_profile","created_at","updated_at") VALUES ('orphan-v5','Unassigned','unknown','2020','2021');
INSERT INTO "project_character_cards_legacy"("project_id","character_card_id") VALUES ('project-v2','card-v5');
INSERT INTO "character_cards"("id","project_id","name","data","avatar_path","revision","created_at","modified_at") VALUES ('card-v5','project-v2','Hero','{"name":"Hero","description":"calm","voice_profile":"calm"}',NULL,1,'2020','2021');
INSERT INTO "character_cards"("id","project_id","name","data","avatar_path","revision","created_at","modified_at") VALUES ('orphan-v5','00000000-0000-0000-0000-000000000001','Unassigned','{"name":"Unassigned","description":"unknown","voice_profile":"unknown"}',NULL,1,'2020','2021');
INSERT INTO "project_character_cards"("project_id","character_card_id") VALUES ('project-v2','card-v5');
INSERT INTO "project_character_cards"("project_id","character_card_id") VALUES ('00000000-0000-0000-0000-000000000001','orphan-v5');
INSERT INTO "restore_journal"("restore_id","token","project_id","destination","row_ids","state","publish_path","publish_state") VALUES ('restore-1','tok','project-v2','/dest','[]','done','/dest/out','published');
INSERT INTO "character_aliases"("id","character_id","project_id","alias","alias_normalized","created_at") VALUES ('alias-v6','char-v6',NULL,'Hero','hero','2026-09-09 05:43:57');
INSERT INTO "project_characters"("project_id","character_id","default_phase_id") VALUES ('project-v2','char-v6','phase-v6');
INSERT INTO "character_phase_boundaries"("id","project_id","file_id","character_id","phase_id","from_idx","from_segment_id","note","decided_by","created_at") VALUES ('cpb-v6','project-v2','file-v2','char-v6','phase-v6',0,'segment-v2','fixture','human','2026-09-09 05:43:57');
INSERT INTO "translation_prompts"("id","name","version","model_target","system_prompt","user_template","character_card_ids","parent_id","is_deleted","created_at","updated_at") VALUES ('prompt-v7','Default',1,NULL,'You translate.','{source}','[]',NULL,0,'2026-09-09 05:43:57','2026-09-09 05:43:57');
INSERT INTO "segment_revisions"("id","segment_id","version","target_text","target_present","source_type","character_card_id","prompt_id","notes","created_at","created_by","operation_id","edit_revision") VALUES ('rev-v8','segment-v2',1,'さようなら',1,'human',NULL,NULL,NULL,'2026-09-09 05:43:57','fixture','op-v8',1);
INSERT INTO "operations"("id","kind","actor_id","request_schema","request_sha256","request_json","outcome_json","created_at","committed_at") VALUES ('op-v8','edit_segment_batch','desktop:local',1,'fixture-hash','{"fixture":true}','{"ok":true}','2026-09-01T00:00:00Z','2026-09-01T00:00:01Z');
INSERT INTO "operation_changes"("operation_id","ordinal","entity_kind","entity_id","before_revision","after_revision","before_json","after_json") VALUES ('op-v8',0,'segment','segment-v2',0,1,'{}','{}');
INSERT INTO "edit_drafts"("client_id","project_id","segment_id","base_revision","generation","latest_target","latest_target_present","pending_operation_id","pending_generation","pending_request_json","state","error_code","updated_at") VALUES ('client-v8','project-v2','segment-v2',1,0,'draft text',1,NULL,NULL,NULL,'dirty',NULL,'2026-09-01T00:00:02Z');
INSERT INTO "operation_dispatches"("operation_id","project_id","kind","actor_id","request_schema","request_sha256","request_json","state","created_at","completed_at","acknowledged_at") VALUES ('dispatch-v9','project-v2','future_batch_kind','desktop:local',7,'future-checksum','future-payload','pending','2026-09-02T00:00:00Z',NULL,NULL);
INSERT INTO "operation_dispatch_legacy"("operation_id") VALUES ('op-v8');
INSERT INTO "operation_dispatch_meta"("singleton","installed_schema") VALUES (1,9);
