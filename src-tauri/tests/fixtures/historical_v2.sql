-- Housecat v2 on-disk schema: v1 plus the staged commit-flow column.
PRAGMA foreign_keys=ON;
CREATE TABLE clients (id TEXT PRIMARY KEY,name TEXT NOT NULL,email TEXT,notes TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),rate_per_word REAL,currency TEXT);
CREATE TABLE projects (id TEXT PRIMARY KEY,name TEXT NOT NULL,source_lang TEXT NOT NULL,target_lang TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),path TEXT NOT NULL,settings TEXT NOT NULL,stats TEXT NOT NULL DEFAULT '{}',client_id TEXT,FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL);
CREATE TABLE project_files (id TEXT PRIMARY KEY,project_id TEXT NOT NULL,filename TEXT NOT NULL,format TEXT NOT NULL,relative_path TEXT NOT NULL,imported_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),stats TEXT NOT NULL DEFAULT '{}',FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE segments (id TEXT PRIMARY KEY,file_id TEXT NOT NULL,project_id TEXT NOT NULL,idx INTEGER NOT NULL,source TEXT NOT NULL,target TEXT NOT NULL DEFAULT '',status TEXT NOT NULL CHECK(status IN ('draft','translated','reviewed','approved','rejected')),locked INTEGER NOT NULL DEFAULT 0,staged INTEGER NOT NULL DEFAULT 0,match_info TEXT,notes TEXT,metadata TEXT,created_at TEXT NOT NULL DEFAULT (datetime('now')),modified_at TEXT NOT NULL DEFAULT (datetime('now')),modified_by TEXT,FOREIGN KEY(file_id) REFERENCES project_files(id) ON DELETE CASCADE,FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE);
CREATE TABLE app_settings (key TEXT PRIMARY KEY,value TEXT NOT NULL,updated_at TEXT NOT NULL DEFAULT (datetime('now')));
CREATE TABLE schema_version (version INTEGER PRIMARY KEY,applied_at TEXT NOT NULL DEFAULT (datetime('now')));
INSERT INTO schema_version(version) VALUES (1),(2);
INSERT INTO clients(id,name,email,notes) VALUES ('client-v2','Legacy client v2','legacy-v2@example.test','preserved');
INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats,client_id) VALUES ('project-v2','Historical v2','en','ja','/historical/v2','{"qa":false}','{"segments":1}','client-v2');
INSERT INTO project_files(id,project_id,filename,format,relative_path,stats) VALUES ('file-v2','project-v2','source.xlf','xliff','source.xlf','{"bytes":24}');
INSERT INTO segments(id,file_id,project_id,idx,source,target,status,locked,staged,match_info,notes,metadata,modified_by) VALUES ('segment-v2','file-v2','project-v2',0,'Goodbye','さようなら','approved',0,1,'{"score":99}','["v2"]','{"origin":"tm"}','fixture');
INSERT INTO app_settings(key,value) VALUES ('historical-sentinel','keep-v2');
