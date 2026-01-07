# HouseCat - Technical Design Document

## Computer-Assisted Translation Tool for Independent Localizers

**Version:** 1.0  
**Last Updated:** January 7, 2026  
**Status:** Draft  

---

## Table of Contents

1. [System Overview](#1-system-overview)
2. [Architecture Deep Dive](#2-architecture-deep-dive)
3. [Data Models](#3-data-models)
4. [Database Design](#4-database-design)
5. [Tauri IPC API](#5-tauri-ipc-api)
6. [TM Engine](#6-tm-engine)
7. [Git Integration](#7-git-integration)
8. [File Parsers](#8-file-parsers)
9. [QA Engine](#9-qa-engine)
10. [MT Integration](#10-mt-integration)
11. [Voice Profiles & Tone Assessment](#11-voice-profiles--tone-assessment)
12. [Style References](#12-style-references)
13. [Encryption & Sync](#13-encryption--sync)
14. [Frontend Architecture](#14-frontend-architecture)
15. [State Management](#15-state-management)
16. [Performance Requirements](#16-performance-requirements)
17. [Security Considerations](#17-security-considerations)
18. [Testing Strategy](#18-testing-strategy)
19. [Build & Distribution](#19-build--distribution)
20. [Directory Structure](#20-directory-structure)

---

## 1. System Overview

### 1.1 Purpose

HouseCat is a desktop CAT (Computer-Assisted Translation) tool built with Tauri (Rust backend, React frontend). It prioritizes translator sovereignty - local-first data storage, proprietary TM protection, and independence from LSPs.

### 1.2 Key Technical Goals

| Goal | Implementation |
|------|----------------|
| **Local-first** | All data in SQLite + Git repos on user's machine |
| **Fast TM matching** | Rust-based fuzzy matching, <100ms for 500K TUs |
| **Embedded Git** | libgit2 via git2-rs, no system Git required |
| **Small binary** | Tauri + system webview, target <20MB |
| **Cross-platform** | Windows, macOS, Linux from single codebase |
| **Offline-capable** | Full functionality without internet |
| **E2E encrypted sync** | Optional, user holds keys |

### 1.3 Technology Stack

```
┌─────────────────────────────────────────────────────────────┐
│ FRONTEND                                                    │
├─────────────────────────────────────────────────────────────┤
│ React 19          │ UI framework                            │
│ TypeScript 5.x    │ Type safety                             │
│ TailwindCSS 4.x   │ Styling                                 │
│ Zustand           │ State management                        │
│ TanStack Query    │ Async state / caching                   │
│ Monaco Editor     │ Code/segment editing                    │
│ D3.js / Dagre     │ Git graph visualization                 │
│ Yjs               │ CRDT for real-time collaboration        │
├─────────────────────────────────────────────────────────────┤
│ BACKEND (Rust)                                              │
├─────────────────────────────────────────────────────────────┤
│ Tauri 2.0         │ Desktop shell + IPC                     │
│ git2              │ libgit2 bindings                        │
│ rusqlite          │ SQLite bindings                         │
│ serde             │ Serialization                           │
│ tokio             │ Async runtime                           │
│ reqwest           │ HTTP client (MT APIs)                   │
│ sodiumoxide       │ libsodium bindings (encryption)         │
│ quick-xml         │ XML parsing (XLIFF)                     │
│ zip               │ Archive handling (DOCX, packages)       │
│ strsim            │ String similarity (fuzzy matching)      │
│ unicode-segmentation │ Text segmentation                    │
├─────────────────────────────────────────────────────────────┤
│ STORAGE                                                     │
├─────────────────────────────────────────────────────────────┤
│ SQLite            │ TM, glossaries, metadata                │
│ Git (libgit2)     │ Version control                         │
│ File system       │ Projects, source/target files           │
└─────────────────────────────────────────────────────────────┘
```

---

## 2. Architecture Deep Dive

### 2.1 Process Model

```
┌─────────────────────────────────────────────────────────────┐
│                    Operating System                          │
├─────────────────────────────────────────────────────────────┤
│                                                              │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              HouseCat Process                        │    │
│  │  ┌────────────────────────────────────────────────┐ │    │
│  │  │           Main Thread (Rust)                   │ │    │
│  │  │  • Tauri runtime                               │ │    │
│  │  │  • Window management                           │ │    │
│  │  │  • IPC command handlers                        │ │    │
│  │  │  • File system operations                      │ │    │
│  │  │  • SQLite connections                          │ │    │
│  │  │  • Git operations                              │ │    │
│  │  └────────────────────────────────────────────────┘ │    │
│  │                        ↕ IPC                         │    │
│  │  ┌────────────────────────────────────────────────┐ │    │
│  │  │         WebView Thread (System WebView)        │ │    │
│  │  │  • React application                           │ │    │
│  │  │  • UI rendering                                │ │    │
│  │  │  • User interaction                            │ │    │
│  │  └────────────────────────────────────────────────┘ │    │
│  │                                                      │    │
│  │  ┌────────────────────────────────────────────────┐ │    │
│  │  │         Background Threads (Rust)              │ │    │
│  │  │  • TM indexing                                 │ │    │
│  │  │  • File parsing                                │ │    │
│  │  │  • MT API calls                                │ │    │
│  │  │  • Sync operations                             │ │    │
│  │  └────────────────────────────────────────────────┘ │    │
│  └─────────────────────────────────────────────────────┘    │
│                                                              │
└─────────────────────────────────────────────────────────────┘
```

### 2.2 Data Flow

```
User Action (Frontend)
        │
        ▼
┌───────────────────┐
│  React Component  │
│  onClick handler  │
└─────────┬─────────┘
          │
          ▼
┌───────────────────┐
│  Zustand Store    │
│  dispatch action  │
└─────────┬─────────┘
          │
          ▼
┌───────────────────┐
│  Tauri invoke()   │
│  IPC to Rust      │
└─────────┬─────────┘
          │
          ▼
┌───────────────────┐
│  Rust Command     │
│  #[tauri::command]│
└─────────┬─────────┘
          │
          ├──────────────────┐
          ▼                  ▼
┌───────────────────┐ ┌───────────────────┐
│  SQLite Query     │ │  Git Operation    │
│  (rusqlite)       │ │  (git2)           │
└─────────┬─────────┘ └─────────┬─────────┘
          │                      │
          └──────────┬───────────┘
                     ▼
┌───────────────────────────────┐
│  Result returned to Frontend  │
│  via IPC                      │
└───────────────────────────────┘
```

### 2.3 Module Structure (Rust Backend)

```
src-tauri/
├── src/
│   ├── main.rs                 # Entry point, Tauri setup
│   ├── lib.rs                  # Library exports
│   ├── commands/               # Tauri IPC commands
│   │   ├── mod.rs
│   │   ├── project.rs          # Project CRUD
│   │   ├── segment.rs          # Segment operations
│   │   ├── tm.rs               # TM operations
│   │   ├── glossary.rs         # Glossary operations
│   │   ├── git.rs              # Version control
│   │   ├── file.rs             # File import/export
│   │   ├── mt.rs               # Machine translation
│   │   ├── qa.rs               # Quality assurance
│   │   └── sync.rs             # Cloud sync
│   ├── core/                   # Core business logic
│   │   ├── mod.rs
│   │   ├── tm_engine.rs        # TM matching algorithms
│   │   ├── fuzzy.rs            # Fuzzy matching
│   │   ├── context.rs          # Context matching (101/102%)
│   │   ├── segmentation.rs     # Text segmentation
│   │   └── qa_rules.rs         # QA rule engine
│   ├── parser/                 # File format parsers
│   │   ├── mod.rs
│   │   ├── xliff.rs            # XLIFF 1.2/2.0
│   │   ├── tmx.rs              # TMX 1.4b
│   │   ├── tbx.rs              # TBX (terminology)
│   │   ├── docx.rs             # Microsoft Word
│   │   ├── xlsx.rs             # Microsoft Excel
│   │   ├── html.rs             # HTML
│   │   ├── json.rs             # JSON (i18n)
│   │   ├── po.rs               # Gettext PO
│   │   ├── srt.rs              # Subtitles
│   │   └── sdlxliff.rs         # Trados SDLXLIFF
│   ├── git/                    # Git integration
│   │   ├── mod.rs
│   │   ├── repo.rs             # Repository management
│   │   ├── branch.rs           # Branch operations
│   │   ├── commit.rs           # Commit operations
│   │   ├── diff.rs             # Diff generation
│   │   └── merge.rs            # Merge operations
│   ├── db/                     # Database layer
│   │   ├── mod.rs
│   │   ├── schema.rs           # Schema definitions
│   │   ├── migrations.rs       # Migration handling
│   │   ├── tm_repo.rs          # TM repository
│   │   ├── glossary_repo.rs    # Glossary repository
│   │   └── project_repo.rs     # Project repository
│   ├── mt/                     # Machine translation
│   │   ├── mod.rs
│   │   ├── deepl.rs            # DeepL API
│   │   ├── openai.rs           # OpenAI API
│   │   ├── ollama.rs           # Local Ollama
│   │   └── provider.rs         # Provider trait
│   ├── crypto/                 # Encryption
│   │   ├── mod.rs
│   │   ├── keys.rs             # Key management
│   │   └── sync_crypto.rs      # E2E sync encryption
│   └── models/                 # Data models
│       ├── mod.rs
│       ├── project.rs
│       ├── segment.rs
│       ├── translation_unit.rs
│       ├── glossary.rs
│       └── voice_profile.rs
├── Cargo.toml
└── tauri.conf.json
```

---

## 3. Data Models

### 3.1 Core Types (Rust)

```rust
// src/models/project.rs

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub path: PathBuf,
    pub settings: ProjectSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub tm_ids: Vec<Uuid>,           // Linked TMs (Master + Project)
    pub glossary_ids: Vec<Uuid>,     // Linked glossaries
    pub mt_provider: Option<MtProvider>,
    pub qa_profile: QaProfile,
    pub voice_profiles: Vec<VoiceProfile>,
    pub auto_propagate: bool,
    pub fuzzy_threshold: u8,         // 50-99
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageCode(pub String);  // BCP 47: "en-US", "ja-JP"

impl LanguageCode {
    pub fn new(code: &str) -> Result<Self, ValidationError> {
        // Validate BCP 47 format
        if Self::is_valid(code) {
            Ok(Self(code.to_string()))
        } else {
            Err(ValidationError::InvalidLanguageCode(code.to_string()))
        }
    }
}
```

```rust
// src/models/segment.rs

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub id: Uuid,
    pub project_id: Uuid,
    pub file_id: Uuid,
    pub index: u32,                    // Order in file
    pub source: SegmentContent,
    pub target: Option<SegmentContent>,
    pub status: SegmentStatus,
    pub match_info: Option<MatchInfo>,
    pub locked: bool,
    pub notes: Vec<Note>,
    pub voice_profile_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentContent {
    pub text: String,
    pub inline_tags: Vec<InlineTag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineTag {
    pub id: String,
    pub tag_type: TagType,
    pub position: usize,      // Character position in text
    pub content: String,      // Original tag content
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TagType {
    Opening,      // <b>
    Closing,      // </b>
    Standalone,   // <br/>
    Placeholder,  // {0}, %s, etc.
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SegmentStatus {
    Untranslated,
    Draft,
    Translated,
    Reviewed,
    Approved,
    Locked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchInfo {
    pub match_type: MatchType,
    pub score: f32,
    pub source: TmSource,
    pub tu_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MatchType {
    Exact,              // 100%
    ContextSingle,      // 101% (preceding matches)
    ContextDouble,      // 102% (preceding + following)
    Fuzzy,              // 50-99%
    MachineTranslation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TmSource {
    Master,
    Project,
    ClientQuarantined,
    MachineTranslation { provider: String },
}
```

```rust
// src/models/translation_unit.rs

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationUnit {
    pub id: Uuid,
    pub source_text: String,
    pub target_text: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub source_hash: u64,           // For fast exact match lookup
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub origin: TuOrigin,
    pub metadata: TuMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TuOrigin {
    MasterTm {
        project_name: String,
        project_id: Option<Uuid>,
        added_at: DateTime<Utc>,
    },
    ProjectTm {
        project_id: Uuid,
    },
    ClientTm {
        client_name: String,
        package_name: String,
        quarantined: bool,
    },
    Import {
        file_path: String,
        imported_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuMetadata {
    pub domain: Option<String>,
    pub client: Option<String>,
    pub creator: Option<String>,
    pub note: Option<String>,
    pub custom: HashMap<String, String>,
}

impl TranslationUnit {
    pub fn compute_hash(text: &str) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let normalized = Self::normalize_for_hash(text);
        let mut hasher = DefaultHasher::new();
        normalized.hash(&mut hasher);
        hasher.finish()
    }
    
    fn normalize_for_hash(text: &str) -> String {
        text.trim()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}
```

```rust
// src/models/glossary.rs

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Glossary {
    pub id: Uuid,
    pub name: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Term {
    pub id: Uuid,
    pub glossary_id: Uuid,
    pub source_term: String,
    pub target_term: String,
    pub part_of_speech: Option<PartOfSpeech>,
    pub definition: Option<String>,
    pub context: Option<String>,
    pub domain: Option<String>,
    pub forbidden: bool,           // Term to avoid
    pub case_sensitive: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PartOfSpeech {
    Noun,
    Verb,
    Adjective,
    Adverb,
    Preposition,
    Other(String),
}
```

```rust
// src/models/voice_profile.rs

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: Uuid,
    pub name: String,
    pub profile_type: VoiceProfileType,
    pub traits: Vec<String>,
    pub avoid: Vec<String>,
    pub reference_lines: Vec<ReferenceLine>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VoiceProfileType {
    Character,
    Narrator,
    SystemText,
    Marketing,
    Technical,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceLine {
    pub source: String,
    pub target: String,
    pub note: Option<String>,
}
```

### 3.2 TypeScript Types (Frontend)

```typescript
// src/types/index.ts

export interface Project {
  id: string;
  name: string;
  sourceLang: string;
  targetLang: string;
  createdAt: string;
  modifiedAt: string;
  path: string;
  settings: ProjectSettings;
}

export interface ProjectSettings {
  tmIds: string[];
  glossaryIds: string[];
  mtProvider: MtProvider | null;
  qaProfile: QaProfile;
  voiceProfiles: VoiceProfile[];
  autoPropagate: boolean;
  fuzzyThreshold: number;
}

export interface Segment {
  id: string;
  projectId: string;
  fileId: string;
  index: number;
  source: SegmentContent;
  target: SegmentContent | null;
  status: SegmentStatus;
  matchInfo: MatchInfo | null;
  locked: boolean;
  notes: Note[];
  voiceProfileId: string | null;
}

export interface SegmentContent {
  text: string;
  inlineTags: InlineTag[];
}

export type SegmentStatus = 
  | 'untranslated' 
  | 'draft' 
  | 'translated' 
  | 'reviewed' 
  | 'approved' 
  | 'locked';

export interface TmMatch {
  tu: TranslationUnit;
  matchType: MatchType;
  score: number;
  source: TmSource;
}

export type MatchType = 
  | 'exact' 
  | 'context_single' 
  | 'context_double' 
  | 'fuzzy' 
  | 'machine_translation';

export type TmSource = 
  | { type: 'master' }
  | { type: 'project' }
  | { type: 'client_quarantined' }
  | { type: 'machine_translation'; provider: string };

// Git/Version Control
export interface GitBranch {
  name: string;
  isHead: boolean;
  commit: GitCommit;
}

export interface GitCommit {
  id: string;
  message: string;
  author: string;
  timestamp: string;
  parentIds: string[];
}

export interface GitGraph {
  commits: GitCommit[];
  branches: GitBranch[];
  edges: GitEdge[];
}

export interface GitEdge {
  from: string;  // commit id
  to: string;    // commit id
}
```

---

## 4. Database Design

### 4.1 SQLite Schema

```sql
-- Master database: ~/.housecat/housecat.db
-- Contains: Master TM, glossaries, settings, project index

-- ============================================================
-- TRANSLATION MEMORY
-- ============================================================

CREATE TABLE translation_memories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    tm_type TEXT NOT NULL CHECK (tm_type IN ('master', 'project', 'client')),
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE TABLE translation_units (
    id TEXT PRIMARY KEY,
    tm_id TEXT NOT NULL REFERENCES translation_memories(id) ON DELETE CASCADE,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL,
    source_hash INTEGER NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    origin_type TEXT NOT NULL,  -- 'master', 'project', 'client', 'import'
    origin_data TEXT,           -- JSON
    metadata TEXT               -- JSON
);

-- Fast exact match lookup
CREATE INDEX idx_tu_source_hash ON translation_units(source_hash, source_lang, target_lang);

-- TM filtering
CREATE INDEX idx_tu_tm_id ON translation_units(tm_id);

-- Full-text search for concordance
CREATE VIRTUAL TABLE tu_fts USING fts5(
    source_text,
    target_text,
    content='translation_units',
    content_rowid='rowid'
);

-- Triggers to keep FTS in sync
CREATE TRIGGER tu_ai AFTER INSERT ON translation_units BEGIN
    INSERT INTO tu_fts(rowid, source_text, target_text) 
    VALUES (NEW.rowid, NEW.source_text, NEW.target_text);
END;

CREATE TRIGGER tu_ad AFTER DELETE ON translation_units BEGIN
    INSERT INTO tu_fts(tu_fts, rowid, source_text, target_text) 
    VALUES ('delete', OLD.rowid, OLD.source_text, OLD.target_text);
END;

CREATE TRIGGER tu_au AFTER UPDATE ON translation_units BEGIN
    INSERT INTO tu_fts(tu_fts, rowid, source_text, target_text) 
    VALUES ('delete', OLD.rowid, OLD.source_text, OLD.target_text);
    INSERT INTO tu_fts(rowid, source_text, target_text) 
    VALUES (NEW.rowid, NEW.source_text, NEW.target_text);
END;

-- ============================================================
-- GLOSSARIES
-- ============================================================

CREATE TABLE glossaries (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE TABLE terms (
    id TEXT PRIMARY KEY,
    glossary_id TEXT NOT NULL REFERENCES glossaries(id) ON DELETE CASCADE,
    source_term TEXT NOT NULL,
    target_term TEXT NOT NULL,
    source_term_lower TEXT NOT NULL,  -- For case-insensitive matching
    part_of_speech TEXT,
    definition TEXT,
    context TEXT,
    domain TEXT,
    forbidden INTEGER NOT NULL DEFAULT 0,
    case_sensitive INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_terms_glossary ON terms(glossary_id);
CREATE INDEX idx_terms_source_lower ON terms(source_term_lower);

-- ============================================================
-- PROJECTS INDEX
-- ============================================================

CREATE TABLE projects_index (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    last_opened_at INTEGER
);

-- ============================================================
-- VOICE PROFILES (Global)
-- ============================================================

CREATE TABLE voice_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    profile_type TEXT NOT NULL,
    traits TEXT NOT NULL,          -- JSON array
    avoid TEXT,                    -- JSON array
    reference_lines TEXT,          -- JSON array
    description TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

-- ============================================================
-- STYLE REFERENCES
-- ============================================================

CREATE TABLE style_references (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    ref_type TEXT NOT NULL,  -- 'segment', 'project', 'document', 'url', 'note'
    source_text TEXT,
    target_text TEXT,
    project_id TEXT,
    project_name TEXT,
    segment_id TEXT,
    document_path TEXT,
    url TEXT,
    note TEXT,
    tags TEXT,               -- JSON array
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_style_refs_tags ON style_references(tags);

-- ============================================================
-- SETTINGS
-- ============================================================

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- ============================================================
-- MT PROVIDER CONFIGS (encrypted API keys)
-- ============================================================

CREATE TABLE mt_providers (
    id TEXT PRIMARY KEY,
    provider_type TEXT NOT NULL,  -- 'deepl', 'openai', 'ollama', etc.
    name TEXT NOT NULL,
    config TEXT NOT NULL,         -- Encrypted JSON
    created_at INTEGER NOT NULL
);
```

### 4.2 Project Database Schema

```sql
-- Project database: <project_path>/.housecat/project.db
-- Contains: Project-specific data, segments, files

-- ============================================================
-- PROJECT METADATA
-- ============================================================

CREATE TABLE project (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    settings TEXT NOT NULL  -- JSON
);

-- ============================================================
-- FILES
-- ============================================================

CREATE TABLE files (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL,           -- Relative to project
    original_path TEXT NOT NULL,  -- Original import path
    file_type TEXT NOT NULL,      -- 'xliff', 'docx', etc.
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    segment_count INTEGER NOT NULL DEFAULT 0,
    translated_count INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

-- ============================================================
-- SEGMENTS
-- ============================================================

CREATE TABLE segments (
    id TEXT PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    source_text TEXT NOT NULL,
    source_tags TEXT,             -- JSON array of inline tags
    target_text TEXT,
    target_tags TEXT,             -- JSON array of inline tags
    status TEXT NOT NULL DEFAULT 'untranslated',
    match_type TEXT,
    match_score REAL,
    match_source TEXT,            -- JSON
    match_tu_id TEXT,
    locked INTEGER NOT NULL DEFAULT 0,
    voice_profile_id TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    UNIQUE(file_id, segment_index)
);

CREATE INDEX idx_segments_file ON segments(file_id);
CREATE INDEX idx_segments_status ON segments(status);

-- ============================================================
-- SEGMENT NOTES
-- ============================================================

CREATE TABLE segment_notes (
    id TEXT PRIMARY KEY,
    segment_id TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
    note_type TEXT NOT NULL,  -- 'comment', 'qa_warning', 'reviewer_note'
    content TEXT NOT NULL,
    author TEXT,
    created_at INTEGER NOT NULL
);

-- ============================================================
-- PROJECT TM (isolated from Master)
-- ============================================================

CREATE TABLE project_tm (
    id TEXT PRIMARY KEY,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL,
    source_hash INTEGER NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    segment_id TEXT REFERENCES segments(id)
);

CREATE INDEX idx_project_tm_hash ON project_tm(source_hash);

-- ============================================================
-- CLIENT TM (Quarantined)
-- ============================================================

CREATE TABLE client_tm (
    id TEXT PRIMARY KEY,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL,
    source_hash INTEGER NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    client_name TEXT NOT NULL,
    package_name TEXT,
    imported_at INTEGER NOT NULL
);

CREATE INDEX idx_client_tm_hash ON client_tm(source_hash);

-- ============================================================
-- STYLE REFERENCE LINKS
-- ============================================================

CREATE TABLE segment_style_refs (
    segment_id TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
    style_ref_id TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (segment_id, style_ref_id)
);
```

---

## 5. Tauri IPC API

### 5.1 Command Structure

```rust
// src/commands/mod.rs

use tauri::command;

// All commands are async and return Result<T, String>
// Errors are serialized as strings for frontend consumption

pub mod project;
pub mod segment;
pub mod tm;
pub mod glossary;
pub mod git;
pub mod file;
pub mod mt;
pub mod qa;
pub mod sync;

// Register all commands with Tauri
pub fn get_handlers() -> impl Fn(tauri::Invoke) {
    tauri::generate_handler![
        // Project
        project::create_project,
        project::open_project,
        project::close_project,
        project::get_project,
        project::update_project_settings,
        project::list_recent_projects,
        
        // Segments
        segment::get_segments,
        segment::get_segment,
        segment::update_segment,
        segment::confirm_segment,
        segment::batch_update_segments,
        segment::filter_segments,
        
        // TM
        tm::get_tm_matches,
        tm::search_tm,
        tm::add_to_tm,
        tm::import_tmx,
        tm::export_tmx,
        tm::merge_to_master,
        tm::get_tm_stats,
        
        // Glossary
        glossary::get_term_matches,
        glossary::search_glossary,
        glossary::add_term,
        glossary::import_glossary,
        glossary::export_glossary,
        
        // Git
        git::get_branches,
        git::get_commit_graph,
        git::create_branch,
        git::switch_branch,
        git::create_checkpoint,
        git::compare_versions,
        git::merge_branch,
        git::rollback_to,
        
        // Files
        file::import_file,
        file::import_package,
        file::export_file,
        file::export_package,
        file::get_file_list,
        
        // MT
        mt::get_mt_translation,
        mt::get_mt_providers,
        mt::test_mt_provider,
        mt::save_mt_config,
        
        // QA
        qa::run_qa_check,
        qa::run_qa_batch,
        qa::get_qa_profile,
        qa::save_qa_profile,
        
        // Voice Profiles
        voice::get_voice_profiles,
        voice::save_voice_profile,
        voice::assess_tone,
        
        // Sync
        sync::start_sync,
        sync::stop_sync,
        sync::get_sync_status,
    ]
}
```

### 5.2 Command Examples

```rust
// src/commands/tm.rs

use crate::core::tm_engine::TmEngine;
use crate::models::{TmMatch, TranslationUnit, TmSource};
use tauri::State;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct AppState {
    pub tm_engine: Arc<RwLock<TmEngine>>,
    pub db: Arc<RwLock<Database>>,
}

#[tauri::command]
pub async fn get_tm_matches(
    state: State<'_, AppState>,
    segment_id: String,
    source_text: String,
    source_lang: String,
    target_lang: String,
    context: TmContext,
) -> Result<Vec<TmMatch>, String> {
    let tm_engine = state.tm_engine.read().await;
    
    tm_engine
        .find_matches(
            &source_text,
            &source_lang,
            &target_lang,
            &context,
        )
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Deserialize)]
pub struct TmContext {
    pub preceding_source: Option<String>,
    pub following_source: Option<String>,
    pub project_id: String,
    pub include_client_tm: bool,
    pub fuzzy_threshold: u8,
    pub max_results: usize,
}

#[tauri::command]
pub async fn add_to_tm(
    state: State<'_, AppState>,
    source_text: String,
    target_text: String,
    source_lang: String,
    target_lang: String,
    target_tm: TmTarget,
    metadata: Option<TuMetadata>,
) -> Result<TranslationUnit, String> {
    let mut tm_engine = state.tm_engine.write().await;
    
    tm_engine
        .add_translation_unit(
            &source_text,
            &target_text,
            &source_lang,
            &target_lang,
            target_tm,
            metadata,
        )
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Deserialize)]
pub enum TmTarget {
    Master,
    Project { project_id: String },
}

#[tauri::command]
pub async fn merge_to_master(
    state: State<'_, AppState>,
    project_id: String,
    tu_ids: Option<Vec<String>>,  // None = merge all
) -> Result<MergeResult, String> {
    let mut tm_engine = state.tm_engine.write().await;
    
    tm_engine
        .merge_project_to_master(&project_id, tu_ids)
        .await
        .map_err(|e| e.to_string())
}
```

```rust
// src/commands/git.rs

use crate::git::{GitRepo, Branch, Commit, DiffResult};
use tauri::State;

#[tauri::command]
pub async fn get_commit_graph(
    state: State<'_, AppState>,
    project_id: String,
    max_commits: Option<usize>,
) -> Result<GitGraph, String> {
    let projects = state.projects.read().await;
    let project = projects.get(&project_id)
        .ok_or("Project not found")?;
    
    let repo = GitRepo::open(&project.path)
        .map_err(|e| e.to_string())?;
    
    repo.get_graph(max_commits.unwrap_or(100))
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct GitGraph {
    pub commits: Vec<Commit>,
    pub branches: Vec<Branch>,
    pub head: String,
}

#[tauri::command]
pub async fn create_branch(
    state: State<'_, AppState>,
    project_id: String,
    branch_name: String,
    message: String,
) -> Result<Branch, String> {
    let projects = state.projects.read().await;
    let project = projects.get(&project_id)
        .ok_or("Project not found")?;
    
    let repo = GitRepo::open(&project.path)
        .map_err(|e| e.to_string())?;
    
    // Create checkpoint first
    repo.create_checkpoint(&message)
        .map_err(|e| e.to_string())?;
    
    // Create and switch to branch
    repo.create_branch(&branch_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn compare_versions(
    state: State<'_, AppState>,
    project_id: String,
    from_ref: String,
    to_ref: String,
) -> Result<DiffResult, String> {
    let projects = state.projects.read().await;
    let project = projects.get(&project_id)
        .ok_or("Project not found")?;
    
    let repo = GitRepo::open(&project.path)
        .map_err(|e| e.to_string())?;
    
    repo.diff(&from_ref, &to_ref)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct DiffResult {
    pub changed_segments: Vec<SegmentDiff>,
    pub stats: DiffStats,
}

#[derive(Debug, Serialize)]
pub struct SegmentDiff {
    pub segment_id: String,
    pub file_path: String,
    pub source_text: String,
    pub old_target: Option<String>,
    pub new_target: Option<String>,
    pub change_type: ChangeType,
}

#[derive(Debug, Serialize)]
pub enum ChangeType {
    Added,
    Modified,
    Deleted,
}
```

### 5.3 Frontend API Client

```typescript
// src/lib/api.ts

import { invoke } from '@tauri-apps/api/core';
import type { 
  Project, 
  Segment, 
  TmMatch, 
  GitGraph, 
  Branch,
  DiffResult 
} from '@/types';

// ============================================================
// PROJECT
// ============================================================

export const projectApi = {
  create: (params: CreateProjectParams) => 
    invoke<Project>('create_project', params),
    
  open: (path: string) => 
    invoke<Project>('open_project', { path }),
    
  close: (projectId: string) => 
    invoke<void>('close_project', { projectId }),
    
  get: (projectId: string) => 
    invoke<Project>('get_project', { projectId }),
    
  updateSettings: (projectId: string, settings: Partial<ProjectSettings>) =>
    invoke<Project>('update_project_settings', { projectId, settings }),
    
  listRecent: () => 
    invoke<RecentProject[]>('list_recent_projects'),
};

// ============================================================
// SEGMENTS
// ============================================================

export const segmentApi = {
  getAll: (projectId: string, fileId?: string) =>
    invoke<Segment[]>('get_segments', { projectId, fileId }),
    
  get: (segmentId: string) =>
    invoke<Segment>('get_segment', { segmentId }),
    
  update: (segmentId: string, target: string) =>
    invoke<Segment>('update_segment', { segmentId, target }),
    
  confirm: (segmentId: string, addToTm: boolean) =>
    invoke<Segment>('confirm_segment', { segmentId, addToTm }),
    
  filter: (projectId: string, filter: SegmentFilter) =>
    invoke<Segment[]>('filter_segments', { projectId, filter }),
};

export interface SegmentFilter {
  status?: SegmentStatus[];
  hasQaWarnings?: boolean;
  searchText?: string;
  fileId?: string;
  voiceProfileId?: string;
}

// ============================================================
// TM
// ============================================================

export const tmApi = {
  getMatches: (params: TmMatchParams) =>
    invoke<TmMatch[]>('get_tm_matches', params),
    
  search: (query: string, sourceLang: string, targetLang: string) =>
    invoke<TmMatch[]>('search_tm', { query, sourceLang, targetLang }),
    
  addToMaster: (sourceText: string, targetText: string, sourceLang: string, targetLang: string) =>
    invoke<TranslationUnit>('add_to_tm', { 
      sourceText, 
      targetText, 
      sourceLang, 
      targetLang,
      targetTm: { type: 'master' }
    }),
    
  importTmx: (path: string, targetTm: 'master' | 'project') =>
    invoke<ImportResult>('import_tmx', { path, targetTm }),
    
  exportTmx: (tmId: string, path: string) =>
    invoke<void>('export_tmx', { tmId, path }),
    
  mergeToMaster: (projectId: string, tuIds?: string[]) =>
    invoke<MergeResult>('merge_to_master', { projectId, tuIds }),
};

export interface TmMatchParams {
  segmentId: string;
  sourceText: string;
  sourceLang: string;
  targetLang: string;
  context: {
    precedingSource?: string;
    followingSource?: string;
    projectId: string;
    includeClientTm: boolean;
    fuzzyThreshold: number;
    maxResults: number;
  };
}

// ============================================================
// GIT
// ============================================================

export const gitApi = {
  getGraph: (projectId: string, maxCommits?: number) =>
    invoke<GitGraph>('get_commit_graph', { projectId, maxCommits }),
    
  getBranches: (projectId: string) =>
    invoke<Branch[]>('get_branches', { projectId }),
    
  createBranch: (projectId: string, branchName: string, message: string) =>
    invoke<Branch>('create_branch', { projectId, branchName, message }),
    
  switchBranch: (projectId: string, branchName: string) =>
    invoke<void>('switch_branch', { projectId, branchName }),
    
  createCheckpoint: (projectId: string, message: string) =>
    invoke<Commit>('create_checkpoint', { projectId, message }),
    
  compare: (projectId: string, fromRef: string, toRef: string) =>
    invoke<DiffResult>('compare_versions', { projectId, fromRef, toRef }),
    
  merge: (projectId: string, branchName: string) =>
    invoke<MergeResult>('merge_branch', { projectId, branchName }),
    
  rollback: (projectId: string, commitId: string) =>
    invoke<void>('rollback_to', { projectId, commitId }),
};

// ============================================================
// MT
// ============================================================

export const mtApi = {
  translate: (text: string, sourceLang: string, targetLang: string, provider?: string) =>
    invoke<MtResult>('get_mt_translation', { text, sourceLang, targetLang, provider }),
    
  getProviders: () =>
    invoke<MtProvider[]>('get_mt_providers'),
    
  testProvider: (providerId: string) =>
    invoke<TestResult>('test_mt_provider', { providerId }),
    
  saveConfig: (provider: MtProviderConfig) =>
    invoke<void>('save_mt_config', { provider }),
};

// ============================================================
// VOICE PROFILES
// ============================================================

export const voiceApi = {
  getProfiles: () =>
    invoke<VoiceProfile[]>('get_voice_profiles'),
    
  saveProfile: (profile: VoiceProfile) =>
    invoke<VoiceProfile>('save_voice_profile', { profile }),
    
  assessTone: (params: ToneAssessParams) =>
    invoke<ToneAssessment>('assess_tone', params),
};

export interface ToneAssessParams {
  sourceText: string;
  targetText: string;
  voiceProfileId: string;
  apiKey: string;  // User's API key
  provider: 'openai' | 'anthropic';
}

export interface ToneAssessment {
  score: number;  // 1-5
  issues: string[];
  suggestions: string[];
}
```

---

## 6. TM Engine

### 6.1 Overview

The TM engine is the core of HouseCat. It provides:
- Exact matching (100%)
- Context matching (101%, 102%)
- Fuzzy matching (configurable threshold)
- Concordance search
- Fast lookups for large TMs (500K+ entries)

### 6.2 Architecture

```rust
// src/core/tm_engine.rs

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct TmEngine {
    // In-memory index for fast lookups
    exact_index: HashMap<u64, Vec<Uuid>>,  // hash -> TU IDs
    
    // Database connection
    db: Arc<Database>,
    
    // Fuzzy matcher
    fuzzy_matcher: FuzzyMatcher,
    
    // Context matcher
    context_matcher: ContextMatcher,
}

impl TmEngine {
    pub async fn find_matches(
        &self,
        source_text: &str,
        source_lang: &str,
        target_lang: &str,
        context: &TmContext,
    ) -> Result<Vec<TmMatch>, TmError> {
        let mut matches = Vec::new();
        
        // 1. Check for context matches (102%, 101%)
        if let Some(preceding) = &context.preceding_source {
            if let Some(following) = &context.following_source {
                // 102% match: both context segments match
                if let Some(m) = self.find_context_double(
                    source_text, preceding, following, source_lang, target_lang
                ).await? {
                    matches.push(m);
                }
            }
            
            // 101% match: preceding segment matches
            if let Some(m) = self.find_context_single(
                source_text, preceding, source_lang, target_lang
            ).await? {
                matches.push(m);
            }
        }
        
        // 2. Check for exact matches (100%)
        let exact = self.find_exact(source_text, source_lang, target_lang).await?;
        matches.extend(exact);
        
        // 3. Check for fuzzy matches
        if context.fuzzy_threshold < 100 {
            let fuzzy = self.find_fuzzy(
                source_text, 
                source_lang, 
                target_lang,
                context.fuzzy_threshold,
            ).await?;
            matches.extend(fuzzy);
        }
        
        // 4. Include client TM if requested (clearly marked)
        if context.include_client_tm {
            let client = self.find_client_matches(
                source_text, source_lang, target_lang, &context.project_id
            ).await?;
            matches.extend(client);
        }
        
        // Sort: context > exact > fuzzy, then by score
        matches.sort_by(|a, b| {
            let type_order = |m: &TmMatch| match m.match_type {
                MatchType::ContextDouble => 0,
                MatchType::ContextSingle => 1,
                MatchType::Exact => 2,
                MatchType::Fuzzy => 3,
                MatchType::MachineTranslation => 4,
            };
            
            type_order(a).cmp(&type_order(b))
                .then(b.score.partial_cmp(&a.score).unwrap())
        });
        
        // Limit results
        matches.truncate(context.max_results);
        
        Ok(matches)
    }
}
```

### 6.3 Fuzzy Matching Algorithm

```rust
// src/core/fuzzy.rs

use strsim::{levenshtein, normalized_levenshtein, sorensen_dice};
use unicode_segmentation::UnicodeSegmentation;

pub struct FuzzyMatcher {
    /// Minimum score threshold (0.0 - 1.0)
    threshold: f32,
    
    /// Algorithm weights
    weights: FuzzyWeights,
}

#[derive(Debug, Clone)]
pub struct FuzzyWeights {
    pub levenshtein: f32,
    pub dice: f32,
    pub word_order: f32,
}

impl Default for FuzzyWeights {
    fn default() -> Self {
        Self {
            levenshtein: 0.5,
            dice: 0.3,
            word_order: 0.2,
        }
    }
}

impl FuzzyMatcher {
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold,
            weights: FuzzyWeights::default(),
        }
    }
    
    /// Calculate fuzzy match score between two strings
    pub fn score(&self, source: &str, candidate: &str) -> f32 {
        let source_norm = self.normalize(source);
        let candidate_norm = self.normalize(candidate);
        
        // Empty string handling
        if source_norm.is_empty() || candidate_norm.is_empty() {
            return 0.0;
        }
        
        // Exact match after normalization
        if source_norm == candidate_norm {
            return 1.0;
        }
        
        // Calculate component scores
        let lev_score = normalized_levenshtein(&source_norm, &candidate_norm) as f32;
        let dice_score = sorensen_dice(&source_norm, &candidate_norm) as f32;
        let word_order_score = self.word_order_score(&source_norm, &candidate_norm);
        
        // Weighted combination
        let score = 
            self.weights.levenshtein * lev_score +
            self.weights.dice * dice_score +
            self.weights.word_order * word_order_score;
        
        score.min(1.0).max(0.0)
    }
    
    /// Check if candidate meets threshold
    pub fn is_match(&self, source: &str, candidate: &str) -> bool {
        self.score(source, candidate) >= self.threshold
    }
    
    /// Normalize string for comparison
    fn normalize(&self, text: &str) -> String {
        text.trim()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    
    /// Calculate word order similarity
    fn word_order_score(&self, source: &str, candidate: &str) -> f32 {
        let source_words: Vec<&str> = source.unicode_words().collect();
        let candidate_words: Vec<&str> = candidate.unicode_words().collect();
        
        if source_words.is_empty() || candidate_words.is_empty() {
            return 0.0;
        }
        
        // Find common words and their positions
        let mut position_diffs = Vec::new();
        
        for (i, word) in source_words.iter().enumerate() {
            if let Some(j) = candidate_words.iter().position(|w| w == word) {
                let diff = (i as f32 - j as f32).abs();
                position_diffs.push(diff);
            }
        }
        
        if position_diffs.is_empty() {
            return 0.0;
        }
        
        // Lower average position difference = higher score
        let avg_diff = position_diffs.iter().sum::<f32>() / position_diffs.len() as f32;
        let max_possible_diff = (source_words.len().max(candidate_words.len())) as f32;
        
        1.0 - (avg_diff / max_possible_diff).min(1.0)
    }
    
    /// Find all matches above threshold
    pub fn find_matches<'a>(
        &self,
        source: &str,
        candidates: impl Iterator<Item = &'a TranslationUnit>,
    ) -> Vec<(&'a TranslationUnit, f32)> {
        candidates
            .filter_map(|tu| {
                let score = self.score(source, &tu.source_text);
                if score >= self.threshold {
                    Some((tu, score))
                } else {
                    None
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_exact_match() {
        let matcher = FuzzyMatcher::new(0.7);
        assert_eq!(matcher.score("Hello world", "Hello world"), 1.0);
    }
    
    #[test]
    fn test_case_insensitive() {
        let matcher = FuzzyMatcher::new(0.7);
        assert_eq!(matcher.score("Hello World", "hello world"), 1.0);
    }
    
    #[test]
    fn test_fuzzy_match() {
        let matcher = FuzzyMatcher::new(0.7);
        let score = matcher.score(
            "The quick brown fox",
            "The quick brown dog"
        );
        assert!(score > 0.7);
        assert!(score < 1.0);
    }
    
    #[test]
    fn test_word_order() {
        let matcher = FuzzyMatcher::new(0.5);
        let score1 = matcher.score("A B C D", "A B C D");
        let score2 = matcher.score("A B C D", "D C B A");
        assert!(score1 > score2);
    }
}
```

### 6.4 Context Matching

```rust
// src/core/context.rs

pub struct ContextMatcher {
    db: Arc<Database>,
}

impl ContextMatcher {
    /// Find 102% match (preceding AND following context match)
    pub async fn find_double_context(
        &self,
        source_text: &str,
        preceding_source: &str,
        following_source: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Option<TmMatch>, TmError> {
        let source_hash = TranslationUnit::compute_hash(source_text);
        let preceding_hash = TranslationUnit::compute_hash(preceding_source);
        let following_hash = TranslationUnit::compute_hash(following_source);
        
        // Query for TUs where this segment AND its context appear together
        let result = sqlx::query_as::<_, TranslationUnit>(r#"
            SELECT tu.* FROM translation_units tu
            INNER JOIN translation_units tu_prev 
                ON tu_prev.source_hash = ?
                AND tu_prev.tm_id = tu.tm_id
            INNER JOIN translation_units tu_next
                ON tu_next.source_hash = ?
                AND tu_next.tm_id = tu.tm_id
            WHERE tu.source_hash = ?
                AND tu.source_lang = ?
                AND tu.target_lang = ?
            -- Check ordering (if we have position metadata)
            ORDER BY tu.modified_at DESC
            LIMIT 1
        "#)
        .bind(preceding_hash as i64)
        .bind(following_hash as i64)
        .bind(source_hash as i64)
        .bind(source_lang)
        .bind(target_lang)
        .fetch_optional(&*self.db)
        .await?;
        
        Ok(result.map(|tu| TmMatch {
            tu,
            match_type: MatchType::ContextDouble,
            score: 1.02,  // 102%
            source: TmSource::Master,
        }))
    }
    
    /// Find 101% match (preceding context matches)
    pub async fn find_single_context(
        &self,
        source_text: &str,
        preceding_source: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Option<TmMatch>, TmError> {
        let source_hash = TranslationUnit::compute_hash(source_text);
        let preceding_hash = TranslationUnit::compute_hash(preceding_source);
        
        let result = sqlx::query_as::<_, TranslationUnit>(r#"
            SELECT tu.* FROM translation_units tu
            INNER JOIN translation_units tu_prev
                ON tu_prev.source_hash = ?
                AND tu_prev.tm_id = tu.tm_id
            WHERE tu.source_hash = ?
                AND tu.source_lang = ?
                AND tu.target_lang = ?
            ORDER BY tu.modified_at DESC
            LIMIT 1
        "#)
        .bind(preceding_hash as i64)
        .bind(source_hash as i64)
        .bind(source_lang)
        .bind(target_lang)
        .fetch_optional(&*self.db)
        .await?;
        
        Ok(result.map(|tu| TmMatch {
            tu,
            match_type: MatchType::ContextSingle,
            score: 1.01,  // 101%
            source: TmSource::Master,
        }))
    }
}
```

### 6.5 TM Index for Performance

```rust
// src/core/tm_engine.rs

impl TmEngine {
    /// Build in-memory index for fast exact lookups
    pub async fn build_index(&mut self) -> Result<(), TmError> {
        self.exact_index.clear();
        
        // Load all TU hashes and IDs
        let entries: Vec<(i64, String)> = sqlx::query_as(
            "SELECT source_hash, id FROM translation_units"
        )
        .fetch_all(&*self.db)
        .await?;
        
        for (hash, id) in entries {
            let uuid = Uuid::parse_str(&id)?;
            self.exact_index
                .entry(hash as u64)
                .or_insert_with(Vec::new)
                .push(uuid);
        }
        
        Ok(())
    }
    
    /// Fast exact match using in-memory index
    pub async fn find_exact(
        &self,
        source_text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<TmMatch>, TmError> {
        let hash = TranslationUnit::compute_hash(source_text);
        
        // Fast lookup in index
        let tu_ids = match self.exact_index.get(&hash) {
            Some(ids) => ids.clone(),
            None => return Ok(Vec::new()),
        };
        
        if tu_ids.is_empty() {
            return Ok(Vec::new());
        }
        
        // Fetch TUs from database (verify language pair)
        let placeholders = tu_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let query = format!(
            "SELECT * FROM translation_units 
             WHERE id IN ({}) AND source_lang = ? AND target_lang = ?",
            placeholders
        );
        
        let mut q = sqlx::query_as::<_, TranslationUnit>(&query);
        for id in &tu_ids {
            q = q.bind(id.to_string());
        }
        q = q.bind(source_lang).bind(target_lang);
        
        let tus: Vec<TranslationUnit> = q.fetch_all(&*self.db).await?;
        
        Ok(tus.into_iter().map(|tu| TmMatch {
            tu,
            match_type: MatchType::Exact,
            score: 1.0,
            source: TmSource::Master,  // TODO: determine actual source
        }).collect())
    }
}
```

---

## 7. Git Integration

### 7.1 Repository Management

```rust
// src/git/repo.rs

use git2::{Repository, Signature, IndexAddOption, ObjectType};
use std::path::Path;

pub struct GitRepo {
    repo: Repository,
}

impl GitRepo {
    /// Initialize a new Git repo for a project
    pub fn init(path: &Path) -> Result<Self, GitError> {
        let repo = Repository::init(path)?;
        
        let git_repo = Self { repo };
        
        // Create .gitignore
        git_repo.create_gitignore()?;
        
        // Initial commit
        git_repo.create_checkpoint("Project created")?;
        
        Ok(git_repo)
    }
    
    /// Open existing repo
    pub fn open(path: &Path) -> Result<Self, GitError> {
        let repo = Repository::open(path)?;
        Ok(Self { repo })
    }
    
    fn create_gitignore(&self) -> Result<(), GitError> {
        let gitignore_content = r#"
# HouseCat ignores
*.tmp
*.bak
.DS_Store
Thumbs.db

# Don't ignore .housecat directory (our project data)
!.housecat/
"#;
        
        let path = self.repo.workdir()
            .ok_or(GitError::NoWorkdir)?
            .join(".gitignore");
        
        std::fs::write(&path, gitignore_content)?;
        
        Ok(())
    }
    
    /// Create a checkpoint (commit)
    pub fn create_checkpoint(&self, message: &str) -> Result<Commit, GitError> {
        let sig = Signature::now("HouseCat", "local@housecat.app")?;
        
        // Stage all changes
        let mut index = self.repo.index()?;
        index.add_all(["*"].iter(), IndexAddOption::DEFAULT, None)?;
        index.write()?;
        
        let tree_id = index.write_tree()?;
        let tree = self.repo.find_tree(tree_id)?;
        
        // Get parent commit (if any)
        let parent = self.repo.head()
            .ok()
            .and_then(|h| h.peel_to_commit().ok());
        
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        
        let oid = self.repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            message,
            &tree,
            &parents,
        )?;
        
        let commit = self.repo.find_commit(oid)?;
        
        Ok(Commit::from_git2(&commit))
    }
    
    /// Get commit graph for visualization
    pub fn get_graph(&self, max_commits: usize) -> Result<GitGraph, GitError> {
        let mut revwalk = self.repo.revwalk()?;
        revwalk.set_sorting(git2::Sort::TIME | git2::Sort::TOPOLOGICAL)?;
        revwalk.push_head()?;
        
        // Also include all branch heads
        for branch in self.repo.branches(None)? {
            let (branch, _) = branch?;
            if let Some(target) = branch.get().target() {
                revwalk.push(target)?;
            }
        }
        
        let mut commits = Vec::new();
        let mut edges = Vec::new();
        
        for oid in revwalk.take(max_commits) {
            let oid = oid?;
            let commit = self.repo.find_commit(oid)?;
            
            let commit_data = Commit::from_git2(&commit);
            
            // Create edges to parents
            for parent_id in &commit_data.parent_ids {
                edges.push(GitEdge {
                    from: commit_data.id.clone(),
                    to: parent_id.clone(),
                });
            }
            
            commits.push(commit_data);
        }
        
        let branches = self.get_branches()?;
        let head = self.repo.head()?.peel_to_commit()?.id().to_string();
        
        Ok(GitGraph {
            commits,
            branches,
            edges,
            head,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub id: String,
    pub short_id: String,
    pub message: String,
    pub author: String,
    pub timestamp: i64,
    pub parent_ids: Vec<String>,
}

impl Commit {
    fn from_git2(commit: &git2::Commit) -> Self {
        Self {
            id: commit.id().to_string(),
            short_id: commit.id().to_string()[..7].to_string(),
            message: commit.message().unwrap_or("").to_string(),
            author: commit.author().name().unwrap_or("Unknown").to_string(),
            timestamp: commit.time().seconds(),
            parent_ids: commit.parent_ids().map(|id| id.to_string()).collect(),
        }
    }
}
```

### 7.2 Branch Operations

```rust
// src/git/branch.rs

impl GitRepo {
    /// Get all branches
    pub fn get_branches(&self) -> Result<Vec<Branch>, GitError> {
        let mut branches = Vec::new();
        
        let head_ref = self.repo.head()?;
        let head_name = head_ref.shorthand().unwrap_or("HEAD");
        
        for branch_result in self.repo.branches(None)? {
            let (branch, branch_type) = branch_result?;
            let name = branch.name()?.unwrap_or("unknown").to_string();
            
            let commit = branch.get()
                .peel_to_commit()
                .map(|c| Commit::from_git2(&c))?;
            
            branches.push(Branch {
                name: name.clone(),
                is_head: name == head_name,
                branch_type: match branch_type {
                    git2::BranchType::Local => BranchType::Local,
                    git2::BranchType::Remote => BranchType::Remote,
                },
                commit,
            });
        }
        
        Ok(branches)
    }
    
    /// Create new branch
    pub fn create_branch(&self, name: &str) -> Result<Branch, GitError> {
        let head_commit = self.repo.head()?.peel_to_commit()?;
        let branch = self.repo.branch(name, &head_commit, false)?;
        
        // Switch to new branch
        let refname = format!("refs/heads/{}", name);
        self.repo.set_head(&refname)?;
        
        Ok(Branch {
            name: name.to_string(),
            is_head: true,
            branch_type: BranchType::Local,
            commit: Commit::from_git2(&head_commit),
        })
    }
    
    /// Switch to branch
    pub fn switch_branch(&self, name: &str) -> Result<(), GitError> {
        let refname = format!("refs/heads/{}", name);
        self.repo.set_head(&refname)?;
        
        // Checkout files
        let head = self.repo.head()?.peel_to_commit()?;
        let tree = head.tree()?;
        
        self.repo.checkout_tree(
            tree.as_object(),
            Some(git2::build::CheckoutBuilder::new().force()),
        )?;
        
        Ok(())
    }
    
    /// Merge branch into current
    pub fn merge_branch(&self, branch_name: &str) -> Result<MergeResult, GitError> {
        let branch_ref = self.repo.find_branch(branch_name, git2::BranchType::Local)?;
        let branch_commit = branch_ref.get().peel_to_commit()?;
        
        let annotated = self.repo.find_annotated_commit(branch_commit.id())?;
        
        let (analysis, _) = self.repo.merge_analysis(&[&annotated])?;
        
        if analysis.is_up_to_date() {
            return Ok(MergeResult::UpToDate);
        }
        
        if analysis.is_fast_forward() {
            // Fast-forward merge
            let refname = format!("refs/heads/{}", self.current_branch_name()?);
            let mut reference = self.repo.find_reference(&refname)?;
            reference.set_target(branch_commit.id(), "Fast-forward merge")?;
            self.repo.checkout_head(Some(
                git2::build::CheckoutBuilder::new().force()
            ))?;
            
            return Ok(MergeResult::FastForward);
        }
        
        // Normal merge
        self.repo.merge(&[&annotated], None, None)?;
        
        // Check for conflicts
        let index = self.repo.index()?;
        if index.has_conflicts() {
            return Ok(MergeResult::Conflicts(self.get_conflicts()?));
        }
        
        // Complete merge with commit
        self.create_merge_commit(branch_name, &branch_commit)?;
        
        Ok(MergeResult::Merged)
    }
    
    fn get_conflicts(&self) -> Result<Vec<ConflictInfo>, GitError> {
        let index = self.repo.index()?;
        let conflicts = index.conflicts()?;
        
        let mut result = Vec::new();
        for conflict in conflicts {
            let conflict = conflict?;
            
            let path = conflict.our
                .or(conflict.their)
                .or(conflict.ancestor)
                .map(|e| String::from_utf8_lossy(&e.path).to_string())
                .unwrap_or_default();
            
            result.push(ConflictInfo {
                path,
                has_our: conflict.our.is_some(),
                has_their: conflict.their.is_some(),
            });
        }
        
        Ok(result)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Branch {
    pub name: String,
    pub is_head: bool,
    pub branch_type: BranchType,
    pub commit: Commit,
}

#[derive(Debug, Clone, Serialize)]
pub enum BranchType {
    Local,
    Remote,
}

#[derive(Debug, Clone, Serialize)]
pub enum MergeResult {
    UpToDate,
    FastForward,
    Merged,
    Conflicts(Vec<ConflictInfo>),
}

#[derive(Debug, Clone, Serialize)]
pub struct ConflictInfo {
    pub path: String,
    pub has_our: bool,
    pub has_their: bool,
}
```

### 7.3 Diff Generation

```rust
// src/git/diff.rs

impl GitRepo {
    /// Compare two versions
    pub fn diff(&self, from_ref: &str, to_ref: &str) -> Result<DiffResult, GitError> {
        let from_commit = self.resolve_ref(from_ref)?;
        let to_commit = self.resolve_ref(to_ref)?;
        
        let from_tree = from_commit.tree()?;
        let to_tree = to_commit.tree()?;
        
        let diff = self.repo.diff_tree_to_tree(
            Some(&from_tree),
            Some(&to_tree),
            None,
        )?;
        
        let mut changed_segments = Vec::new();
        let mut stats = DiffStats::default();
        
        diff.foreach(
            &mut |delta, _| {
                // File-level callback
                true
            },
            None,
            None,
            Some(&mut |delta, _hunk, line| {
                // Line-level callback
                // Parse segment changes from project.db diffs
                // This is simplified - actual impl would parse SQLite diffs
                true
            }),
        )?;
        
        // For segment-level diffs, we compare the project databases
        changed_segments = self.compare_segment_databases(&from_commit, &to_commit)?;
        
        stats.files_changed = diff.stats()?.files_changed();
        stats.insertions = diff.stats()?.insertions();
        stats.deletions = diff.stats()?.deletions();
        
        Ok(DiffResult {
            changed_segments,
            stats,
        })
    }
    
    fn resolve_ref(&self, refspec: &str) -> Result<git2::Commit, GitError> {
        let obj = self.repo.revparse_single(refspec)?;
        obj.peel_to_commit().map_err(Into::into)
    }
    
    fn compare_segment_databases(
        &self,
        from_commit: &git2::Commit,
        to_commit: &git2::Commit,
    ) -> Result<Vec<SegmentDiff>, GitError> {
        // Extract project.db from each commit and compare
        // This is a simplified version - actual implementation would:
        // 1. Extract .housecat/project.db blob from each tree
        // 2. Load into temporary SQLite databases
        // 3. Compare segments table
        
        // For now, return empty (would implement full comparison)
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiffStats {
    pub files_changed: usize,
    pub insertions: usize,
    pub deletions: usize,
    pub segments_added: usize,
    pub segments_modified: usize,
    pub segments_deleted: usize,
}
```

---

## 8. File Parsers

### 8.1 Parser Trait

```rust
// src/parser/mod.rs

use crate::models::{Segment, SegmentContent, InlineTag};

/// Trait for all file format parsers
pub trait FileParser: Send + Sync {
    /// Parse file into segments
    fn parse(&self, content: &[u8]) -> Result<ParsedFile, ParseError>;
    
    /// Reconstruct file with translations
    fn reconstruct(&self, original: &[u8], segments: &[Segment]) -> Result<Vec<u8>, ParseError>;
    
    /// File extensions this parser handles
    fn extensions(&self) -> &[&str];
    
    /// MIME types this parser handles
    fn mime_types(&self) -> &[&str];
}

#[derive(Debug)]
pub struct ParsedFile {
    pub segments: Vec<ExtractedSegment>,
    pub metadata: FileMetadata,
}

#[derive(Debug)]
pub struct ExtractedSegment {
    pub index: u32,
    pub source: SegmentContent,
    pub target: Option<SegmentContent>,
    pub context: Option<String>,      // For translator reference
    pub max_length: Option<usize>,    // Character limit
    pub notes: Vec<String>,
}

#[derive(Debug, Default)]
pub struct FileMetadata {
    pub source_lang: Option<String>,
    pub target_lang: Option<String>,
    pub original_format: String,
    pub tool: Option<String>,
    pub custom: HashMap<String, String>,
}

/// Registry of all parsers
pub struct ParserRegistry {
    parsers: Vec<Box<dyn FileParser>>,
}

impl ParserRegistry {
    pub fn new() -> Self {
        let mut registry = Self { parsers: Vec::new() };
        
        // Register all parsers
        registry.register(Box::new(XliffParser::new()));
        registry.register(Box::new(TmxParser::new()));
        registry.register(Box::new(DocxParser::new()));
        registry.register(Box::new(HtmlParser::new()));
        registry.register(Box::new(JsonParser::new()));
        registry.register(Box::new(PoParser::new()));
        registry.register(Box::new(SrtParser::new()));
        registry.register(Box::new(SdlXliffParser::new()));
        
        registry
    }
    
    pub fn register(&mut self, parser: Box<dyn FileParser>) {
        self.parsers.push(parser);
    }
    
    pub fn get_parser(&self, path: &Path) -> Option<&dyn FileParser> {
        let ext = path.extension()?.to_str()?;
        
        self.parsers
            .iter()
            .find(|p| p.extensions().contains(&ext))
            .map(|p| p.as_ref())
    }
}
```

### 8.2 XLIFF Parser

```rust
// src/parser/xliff.rs

use quick_xml::events::{Event, BytesStart};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

pub struct XliffParser {
    version: XliffVersion,
}

#[derive(Debug, Clone, Copy)]
pub enum XliffVersion {
    V12,  // XLIFF 1.2
    V20,  // XLIFF 2.0
}

impl XliffParser {
    pub fn new() -> Self {
        Self { version: XliffVersion::V12 }
    }
    
    fn detect_version(content: &[u8]) -> XliffVersion {
        let content_str = String::from_utf8_lossy(content);
        if content_str.contains("urn:oasis:names:tc:xliff:document:2.0") {
            XliffVersion::V20
        } else {
            XliffVersion::V12
        }
    }
}

impl FileParser for XliffParser {
    fn parse(&self, content: &[u8]) -> Result<ParsedFile, ParseError> {
        let version = Self::detect_version(content);
        
        match version {
            XliffVersion::V12 => self.parse_v12(content),
            XliffVersion::V20 => self.parse_v20(content),
        }
    }
    
    fn reconstruct(&self, original: &[u8], segments: &[Segment]) -> Result<Vec<u8>, ParseError> {
        let version = Self::detect_version(original);
        
        match version {
            XliffVersion::V12 => self.reconstruct_v12(original, segments),
            XliffVersion::V20 => self.reconstruct_v20(original, segments),
        }
    }
    
    fn extensions(&self) -> &[&str] {
        &["xlf", "xliff"]
    }
    
    fn mime_types(&self) -> &[&str] {
        &["application/xliff+xml", "application/x-xliff+xml"]
    }
}

impl XliffParser {
    fn parse_v12(&self, content: &[u8]) -> Result<ParsedFile, ParseError> {
        let mut reader = Reader::from_reader(content);
        reader.trim_text(true);
        
        let mut segments = Vec::new();
        let mut metadata = FileMetadata::default();
        metadata.original_format = "xliff".to_string();
        
        let mut buf = Vec::new();
        let mut current_segment: Option<ExtractedSegmentBuilder> = None;
        let mut in_source = false;
        let mut in_target = false;
        let mut segment_index = 0u32;
        
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"file" => {
                            // Extract source/target language
                            for attr in e.attributes() {
                                let attr = attr?;
                                match attr.key.as_ref() {
                                    b"source-language" => {
                                        metadata.source_lang = Some(
                                            String::from_utf8_lossy(&attr.value).to_string()
                                        );
                                    }
                                    b"target-language" => {
                                        metadata.target_lang = Some(
                                            String::from_utf8_lossy(&attr.value).to_string()
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"trans-unit" => {
                            let mut builder = ExtractedSegmentBuilder::new(segment_index);
                            segment_index += 1;
                            
                            // Get unit ID
                            for attr in e.attributes() {
                                let attr = attr?;
                                if attr.key.as_ref() == b"id" {
                                    builder.id = Some(
                                        String::from_utf8_lossy(&attr.value).to_string()
                                    );
                                }
                            }
                            
                            current_segment = Some(builder);
                        }
                        b"source" => {
                            in_source = true;
                        }
                        b"target" => {
                            in_target = true;
                        }
                        // Handle inline tags
                        b"g" | b"x" | b"bx" | b"ex" | b"ph" | b"bpt" | b"ept" => {
                            if let Some(ref mut seg) = current_segment {
                                let tag = self.parse_inline_tag(e)?;
                                if in_source {
                                    seg.source_tags.push(tag);
                                } else if in_target {
                                    seg.target_tags.push(tag);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if let Some(ref mut seg) = current_segment {
                        let text = e.unescape()?.to_string();
                        if in_source {
                            seg.source_text.push_str(&text);
                        } else if in_target {
                            seg.target_text.push_str(&text);
                        }
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"trans-unit" => {
                            if let Some(builder) = current_segment.take() {
                                segments.push(builder.build());
                            }
                        }
                        b"source" => in_source = false,
                        b"target" => in_target = false,
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParseError::XmlError(e.to_string())),
                _ => {}
            }
            buf.clear();
        }
        
        Ok(ParsedFile { segments, metadata })
    }
    
    fn parse_inline_tag(&self, element: &BytesStart) -> Result<InlineTag, ParseError> {
        let tag_type = match element.name().as_ref() {
            b"g" | b"bpt" => TagType::Opening,
            b"ept" => TagType::Closing,
            b"x" | b"ph" => TagType::Standalone,
            b"bx" => TagType::Opening,
            b"ex" => TagType::Closing,
            _ => TagType::Placeholder,
        };
        
        let mut id = String::new();
        for attr in element.attributes() {
            let attr = attr?;
            if attr.key.as_ref() == b"id" {
                id = String::from_utf8_lossy(&attr.value).to_string();
                break;
            }
        }
        
        Ok(InlineTag {
            id,
            tag_type,
            position: 0,  // Will be calculated later
            content: String::new(),
        })
    }
    
    fn parse_v20(&self, content: &[u8]) -> Result<ParsedFile, ParseError> {
        // XLIFF 2.0 parsing - similar structure but different element names
        // <unit> instead of <trans-unit>
        // <segment> contains <source> and <target>
        // Different inline tag elements
        
        // Implementation similar to v12 but with v2.0 elements
        todo!("XLIFF 2.0 parsing")
    }
    
    fn reconstruct_v12(&self, original: &[u8], segments: &[Segment]) -> Result<Vec<u8>, ParseError> {
        // Parse original, replace targets, write back
        let mut reader = Reader::from_reader(original);
        let mut writer = Writer::new(Vec::new());
        
        let segment_map: HashMap<String, &Segment> = segments
            .iter()
            .filter_map(|s| s.xliff_id.as_ref().map(|id| (id.clone(), s)))
            .collect();
        
        let mut buf = Vec::new();
        let mut current_unit_id: Option<String> = None;
        let mut skip_target_content = false;
        
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"trans-unit" => {
                            for attr in e.attributes() {
                                let attr = attr?;
                                if attr.key.as_ref() == b"id" {
                                    current_unit_id = Some(
                                        String::from_utf8_lossy(&attr.value).to_string()
                                    );
                                }
                            }
                            writer.write_event(Event::Start(e.clone()))?;
                        }
                        b"target" => {
                            writer.write_event(Event::Start(e.clone()))?;
                            
                            // Replace target content
                            if let Some(ref unit_id) = current_unit_id {
                                if let Some(segment) = segment_map.get(unit_id) {
                                    if let Some(ref target) = segment.target {
                                        writer.write_event(Event::Text(
                                            BytesText::new(&target.text)
                                        ))?;
                                        skip_target_content = true;
                                    }
                                }
                            }
                        }
                        _ => {
                            if !skip_target_content {
                                writer.write_event(Event::Start(e.clone()))?;
                            }
                        }
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if !skip_target_content {
                        writer.write_event(Event::Text(e.clone()))?;
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"trans-unit" => {
                            current_unit_id = None;
                            writer.write_event(Event::End(e.clone()))?;
                        }
                        b"target" => {
                            skip_target_content = false;
                            writer.write_event(Event::End(e.clone()))?;
                        }
                        _ => {
                            writer.write_event(Event::End(e.clone()))?;
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Ok(e) => writer.write_event(e)?,
                Err(e) => return Err(ParseError::XmlError(e.to_string())),
            }
            buf.clear();
        }
        
        Ok(writer.into_inner())
    }
    
    fn reconstruct_v20(&self, original: &[u8], segments: &[Segment]) -> Result<Vec<u8>, ParseError> {
        todo!("XLIFF 2.0 reconstruction")
    }
}

struct ExtractedSegmentBuilder {
    index: u32,
    id: Option<String>,
    source_text: String,
    source_tags: Vec<InlineTag>,
    target_text: String,
    target_tags: Vec<InlineTag>,
}

impl ExtractedSegmentBuilder {
    fn new(index: u32) -> Self {
        Self {
            index,
            id: None,
            source_text: String::new(),
            source_tags: Vec::new(),
            target_text: String::new(),
            target_tags: Vec::new(),
        }
    }
    
    fn build(self) -> ExtractedSegment {
        ExtractedSegment {
            index: self.index,
            source: SegmentContent {
                text: self.source_text,
                inline_tags: self.source_tags,
            },
            target: if self.target_text.is_empty() {
                None
            } else {
                Some(SegmentContent {
                    text: self.target_text,
                    inline_tags: self.target_tags,
                })
            },
            context: None,
            max_length: None,
            notes: Vec::new(),
        }
    }
}
```

### 8.3 DOCX Parser

```rust
// src/parser/docx.rs

use zip::ZipArchive;
use quick_xml::reader::Reader;
use std::io::{Read, Cursor};

pub struct DocxParser;

impl DocxParser {
    pub fn new() -> Self {
        Self
    }
}

impl FileParser for DocxParser {
    fn parse(&self, content: &[u8]) -> Result<ParsedFile, ParseError> {
        let cursor = Cursor::new(content);
        let mut archive = ZipArchive::new(cursor)?;
        
        // Read document.xml
        let mut doc_xml = String::new();
        archive.by_name("word/document.xml")?.read_to_string(&mut doc_xml)?;
        
        let segments = self.extract_segments(&doc_xml)?;
        
        Ok(ParsedFile {
            segments,
            metadata: FileMetadata {
                original_format: "docx".to_string(),
                ..Default::default()
            },
        })
    }
    
    fn reconstruct(&self, original: &[u8], segments: &[Segment]) -> Result<Vec<u8>, ParseError> {
        let cursor = Cursor::new(original);
        let mut archive = ZipArchive::new(cursor)?;
        
        // Read original document.xml
        let mut doc_xml = String::new();
        archive.by_name("word/document.xml")?.read_to_string(&mut doc_xml)?;
        
        // Replace text content
        let new_doc_xml = self.replace_segments(&doc_xml, segments)?;
        
        // Rebuild zip
        let mut output = Vec::new();
        {
            let mut zip_writer = zip::ZipWriter::new(Cursor::new(&mut output));
            
            for i in 0..archive.len() {
                let mut file = archive.by_index(i)?;
                let name = file.name().to_string();
                
                zip_writer.start_file(&name, zip::write::FileOptions::default())?;
                
                if name == "word/document.xml" {
                    zip_writer.write_all(new_doc_xml.as_bytes())?;
                } else {
                    let mut content = Vec::new();
                    file.read_to_end(&mut content)?;
                    zip_writer.write_all(&content)?;
                }
            }
            
            zip_writer.finish()?;
        }
        
        Ok(output)
    }
    
    fn extensions(&self) -> &[&str] {
        &["docx"]
    }
    
    fn mime_types(&self) -> &[&str] {
        &["application/vnd.openxmlformats-officedocument.wordprocessingml.document"]
    }
}

impl DocxParser {
    fn extract_segments(&self, xml: &str) -> Result<Vec<ExtractedSegment>, ParseError> {
        let mut reader = Reader::from_str(xml);
        reader.trim_text(true);
        
        let mut segments = Vec::new();
        let mut buf = Vec::new();
        let mut current_text = String::new();
        let mut segment_index = 0u32;
        let mut in_paragraph = false;
        let mut in_text = false;
        
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.local_name().as_ref() {
                        b"p" => {  // Paragraph
                            in_paragraph = true;
                            current_text.clear();
                        }
                        b"t" => {  // Text run
                            in_text = true;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_text {
                        current_text.push_str(&e.unescape()?.to_string());
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.local_name().as_ref() {
                        b"p" => {
                            if !current_text.trim().is_empty() {
                                segments.push(ExtractedSegment {
                                    index: segment_index,
                                    source: SegmentContent {
                                        text: current_text.clone(),
                                        inline_tags: Vec::new(),
                                    },
                                    target: None,
                                    context: None,
                                    max_length: None,
                                    notes: Vec::new(),
                                });
                                segment_index += 1;
                            }
                            in_paragraph = false;
                            current_text.clear();
                        }
                        b"t" => {
                            in_text = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParseError::XmlError(e.to_string())),
                _ => {}
            }
            buf.clear();
        }
        
        Ok(segments)
    }
    
    fn replace_segments(&self, xml: &str, segments: &[Segment]) -> Result<String, ParseError> {
        // Build segment map by index
        let segment_map: HashMap<u32, &Segment> = segments
            .iter()
            .map(|s| (s.index, s))
            .collect();
        
        // This is simplified - actual impl would preserve formatting
        // and handle complex DOCX structures
        
        // For now, return original (would implement full replacement)
        Ok(xml.to_string())
    }
}
```

---

## 9. QA Engine

### 9.1 QA Rule System

```rust
// src/core/qa_rules.rs

use regex::Regex;

pub struct QaEngine {
    rules: Vec<Box<dyn QaRule>>,
    profile: QaProfile,
}

pub trait QaRule: Send + Sync {
    fn name(&self) -> &str;
    fn check(&self, segment: &Segment, context: &QaContext) -> Vec<QaIssue>;
    fn severity(&self) -> Severity;
    fn can_auto_fix(&self) -> bool { false }
    fn auto_fix(&self, segment: &Segment) -> Option<String> { None }
}

#[derive(Debug, Clone, Serialize)]
pub struct QaIssue {
    pub rule_name: String,
    pub message: String,
    pub severity: Severity,
    pub span: Option<TextSpan>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone)]
pub struct QaContext {
    pub source_lang: String,
    pub target_lang: String,
    pub glossary_terms: Vec<Term>,
    pub project_settings: ProjectSettings,
}

#[derive(Debug, Clone, Serialize)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
}

impl QaEngine {
    pub fn new(profile: QaProfile) -> Self {
        let mut rules: Vec<Box<dyn QaRule>> = Vec::new();
        
        // Register built-in rules
        rules.push(Box::new(EmptyTargetRule));
        rules.push(Box::new(UnchangedTargetRule));
        rules.push(Box::new(DoubleSpaceRule));
        rules.push(Box::new(TagConsistencyRule));
        rules.push(Box::new(NumberConsistencyRule));
        rules.push(Box::new(PunctuationConsistencyRule));
        rules.push(Box::new(TerminologyRule));
        rules.push(Box::new(LeadingTrailingSpaceRule));
        rules.push(Box::new(BracketConsistencyRule));
        
        Self { rules, profile }
    }
    
    pub fn check(&self, segment: &Segment, context: &QaContext) -> Vec<QaIssue> {
        let mut issues = Vec::new();
        
        for rule in &self.rules {
            if self.profile.is_enabled(rule.name()) {
                let rule_issues = rule.check(segment, context);
                issues.extend(rule_issues);
            }
        }
        
        // Sort by severity
        issues.sort_by_key(|i| match i.severity {
            Severity::Error => 0,
            Severity::Warning => 1,
            Severity::Info => 2,
        });
        
        issues
    }
    
    pub fn check_batch(&self, segments: &[Segment], context: &QaContext) -> HashMap<Uuid, Vec<QaIssue>> {
        segments
            .par_iter()
            .map(|s| (s.id, self.check(s, context)))
            .collect()
    }
}

// ============================================================
// BUILT-IN RULES
// ============================================================

pub struct EmptyTargetRule;

impl QaRule for EmptyTargetRule {
    fn name(&self) -> &str { "empty_target" }
    
    fn check(&self, segment: &Segment, _context: &QaContext) -> Vec<QaIssue> {
        if segment.target.is_none() || segment.target.as_ref().map(|t| t.text.trim().is_empty()).unwrap_or(true) {
            if segment.status != SegmentStatus::Untranslated {
                return vec![QaIssue {
                    rule_name: self.name().to_string(),
                    message: "Target segment is empty".to_string(),
                    severity: Severity::Error,
                    span: None,
                    suggestions: Vec::new(),
                }];
            }
        }
        Vec::new()
    }
    
    fn severity(&self) -> Severity { Severity::Error }
}

pub struct TagConsistencyRule;

impl QaRule for TagConsistencyRule {
    fn name(&self) -> &str { "tag_consistency" }
    
    fn check(&self, segment: &Segment, _context: &QaContext) -> Vec<QaIssue> {
        let mut issues = Vec::new();
        
        let source_tags: HashSet<_> = segment.source.inline_tags
            .iter()
            .map(|t| &t.id)
            .collect();
        
        if let Some(ref target) = segment.target {
            let target_tags: HashSet<_> = target.inline_tags
                .iter()
                .map(|t| &t.id)
                .collect();
            
            // Check for missing tags
            for tag_id in source_tags.difference(&target_tags) {
                issues.push(QaIssue {
                    rule_name: self.name().to_string(),
                    message: format!("Missing tag: {}", tag_id),
                    severity: Severity::Error,
                    span: None,
                    suggestions: Vec::new(),
                });
            }
            
            // Check for extra tags
            for tag_id in target_tags.difference(&source_tags) {
                issues.push(QaIssue {
                    rule_name: self.name().to_string(),
                    message: format!("Extra tag not in source: {}", tag_id),
                    severity: Severity::Warning,
                    span: None,
                    suggestions: Vec::new(),
                });
            }
        }
        
        issues
    }
    
    fn severity(&self) -> Severity { Severity::Error }
}

pub struct NumberConsistencyRule;

impl QaRule for NumberConsistencyRule {
    fn name(&self) -> &str { "number_consistency" }
    
    fn check(&self, segment: &Segment, _context: &QaContext) -> Vec<QaIssue> {
        lazy_static! {
            static ref NUMBER_RE: Regex = Regex::new(r"\d+([.,]\d+)?").unwrap();
        }
        
        let source_numbers: Vec<_> = NUMBER_RE
            .find_iter(&segment.source.text)
            .map(|m| m.as_str())
            .collect();
        
        if let Some(ref target) = segment.target {
            let target_numbers: Vec<_> = NUMBER_RE
                .find_iter(&target.text)
                .map(|m| m.as_str())
                .collect();
            
            // Check each source number appears in target
            for num in &source_numbers {
                // Allow for locale differences (1,000 vs 1.000)
                let normalized = num.replace(",", "").replace(".", "");
                let found = target_numbers.iter().any(|tn| {
                    tn.replace(",", "").replace(".", "") == normalized
                });
                
                if !found {
                    return vec![QaIssue {
                        rule_name: self.name().to_string(),
                        message: format!("Number '{}' in source not found in target", num),
                        severity: Severity::Warning,
                        span: None,
                        suggestions: Vec::new(),
                    }];
                }
            }
        }
        
        Vec::new()
    }
    
    fn severity(&self) -> Severity { Severity::Warning }
}

pub struct TerminologyRule;

impl QaRule for TerminologyRule {
    fn name(&self) -> &str { "terminology" }
    
    fn check(&self, segment: &Segment, context: &QaContext) -> Vec<QaIssue> {
        let mut issues = Vec::new();
        
        if let Some(ref target) = segment.target {
            for term in &context.glossary_terms {
                let source_lower = segment.source.text.to_lowercase();
                let target_lower = target.text.to_lowercase();
                
                // Check if source contains term
                let term_in_source = if term.case_sensitive {
                    segment.source.text.contains(&term.source_term)
                } else {
                    source_lower.contains(&term.source_term.to_lowercase())
                };
                
                if term_in_source {
                    // Check if target contains expected translation
                    let term_in_target = if term.case_sensitive {
                        target.text.contains(&term.target_term)
                    } else {
                        target_lower.contains(&term.target_term.to_lowercase())
                    };
                    
                    if !term_in_target {
                        let severity = if term.forbidden {
                            Severity::Error
                        } else {
                            Severity::Warning
                        };
                        
                        issues.push(QaIssue {
                            rule_name: self.name().to_string(),
                            message: format!(
                                "Term '{}' should be translated as '{}'",
                                term.source_term, term.target_term
                            ),
                            severity,
                            span: None,
                            suggestions: vec![term.target_term.clone()],
                        });
                    }
                }
            }
        }
        
        issues
    }
    
    fn severity(&self) -> Severity { Severity::Warning }
}

pub struct DoubleSpaceRule;

impl QaRule for DoubleSpaceRule {
    fn name(&self) -> &str { "double_space" }
    
    fn check(&self, segment: &Segment, _context: &QaContext) -> Vec<QaIssue> {
        if let Some(ref target) = segment.target {
            if target.text.contains("  ") {
                let span = target.text.find("  ").map(|start| TextSpan {
                    start,
                    end: start + 2,
                });
                
                return vec![QaIssue {
                    rule_name: self.name().to_string(),
                    message: "Double space detected".to_string(),
                    severity: Severity::Warning,
                    span,
                    suggestions: vec![target.text.replace("  ", " ")],
                }];
            }
        }
        Vec::new()
    }
    
    fn severity(&self) -> Severity { Severity::Warning }
    
    fn can_auto_fix(&self) -> bool { true }
    
    fn auto_fix(&self, segment: &Segment) -> Option<String> {
        segment.target.as_ref().map(|t| {
            let mut fixed = t.text.clone();
            while fixed.contains("  ") {
                fixed = fixed.replace("  ", " ");
            }
            fixed
        })
    }
}
```

---

## 10. MT Integration

### 10.1 Provider Trait

```rust
// src/mt/provider.rs

use async_trait::async_trait;

#[async_trait]
pub trait MtProvider: Send + Sync {
    fn name(&self) -> &str;
    
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<MtResult, MtError>;
    
    async fn translate_batch(
        &self,
        texts: &[&str],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<MtResult>, MtError>;
    
    fn supports_language_pair(&self, source: &str, target: &str) -> bool;
    
    fn requires_api_key(&self) -> bool { true }
}

#[derive(Debug, Clone, Serialize)]
pub struct MtResult {
    pub translation: String,
    pub confidence: Option<f32>,
    pub alternatives: Vec<String>,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MtProviderConfig {
    pub id: String,
    pub provider_type: MtProviderType,
    pub name: String,
    pub api_key: Option<String>,  // Encrypted
    pub endpoint: Option<String>,  // For custom/self-hosted
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MtProviderType {
    DeepL,
    OpenAI,
    Anthropic,
    Ollama,
    GoogleTranslate,
    Custom,
}
```

### 10.2 DeepL Provider

```rust
// src/mt/deepl.rs

use reqwest::Client;

pub struct DeepLProvider {
    client: Client,
    api_key: String,
    is_pro: bool,
}

impl DeepLProvider {
    pub fn new(api_key: String) -> Self {
        let is_pro = !api_key.ends_with(":fx");
        Self {
            client: Client::new(),
            api_key,
            is_pro,
        }
    }
    
    fn base_url(&self) -> &str {
        if self.is_pro {
            "https://api.deepl.com/v2"
        } else {
            "https://api-free.deepl.com/v2"
        }
    }
}

#[async_trait]
impl MtProvider for DeepLProvider {
    fn name(&self) -> &str { "DeepL" }
    
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<MtResult, MtError> {
        let url = format!("{}/translate", self.base_url());
        
        let response = self.client
            .post(&url)
            .header("Authorization", format!("DeepL-Auth-Key {}", self.api_key))
            .form(&[
                ("text", text),
                ("source_lang", &source_lang.to_uppercase()),
                ("target_lang", &target_lang.to_uppercase()),
            ])
            .send()
            .await?;
        
        if !response.status().is_success() {
            let error = response.text().await?;
            return Err(MtError::ApiError(error));
        }
        
        let result: DeepLResponse = response.json().await?;
        
        Ok(MtResult {
            translation: result.translations[0].text.clone(),
            confidence: None,
            alternatives: Vec::new(),
            provider: "DeepL".to_string(),
        })
    }
    
    async fn translate_batch(
        &self,
        texts: &[&str],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<MtResult>, MtError> {
        // DeepL supports batch requests
        let url = format!("{}/translate", self.base_url());
        
        let mut form = vec![
            ("source_lang", source_lang.to_uppercase()),
            ("target_lang", target_lang.to_uppercase()),
        ];
        
        for text in texts {
            form.push(("text", text.to_string()));
        }
        
        let response = self.client
            .post(&url)
            .header("Authorization", format!("DeepL-Auth-Key {}", self.api_key))
            .form(&form)
            .send()
            .await?;
        
        let result: DeepLResponse = response.json().await?;
        
        Ok(result.translations.into_iter().map(|t| MtResult {
            translation: t.text,
            confidence: None,
            alternatives: Vec::new(),
            provider: "DeepL".to_string(),
        }).collect())
    }
    
    fn supports_language_pair(&self, _source: &str, _target: &str) -> bool {
        true  // DeepL supports most common pairs
    }
}

#[derive(Debug, Deserialize)]
struct DeepLResponse {
    translations: Vec<DeepLTranslation>,
}

#[derive(Debug, Deserialize)]
struct DeepLTranslation {
    text: String,
    detected_source_language: Option<String>,
}
```

### 10.3 Ollama Provider (Local)

```rust
// src/mt/ollama.rs

pub struct OllamaProvider {
    client: Client,
    endpoint: String,
    model: String,
}

impl OllamaProvider {
    pub fn new(endpoint: Option<String>, model: String) -> Self {
        Self {
            client: Client::new(),
            endpoint: endpoint.unwrap_or_else(|| "http://localhost:11434".to_string()),
            model,
        }
    }
}

#[async_trait]
impl MtProvider for OllamaProvider {
    fn name(&self) -> &str { "Ollama (Local)" }
    
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<MtResult, MtError> {
        let prompt = format!(
            "Translate the following text from {} to {}. \
             Output only the translation, nothing else.\n\n{}",
            source_lang, target_lang, text
        );
        
        let response = self.client
            .post(format!("{}/api/generate", self.endpoint))
            .json(&serde_json::json!({
                "model": self.model,
                "prompt": prompt,
                "stream": false,
            }))
            .send()
            .await?;
        
        let result: OllamaResponse = response.json().await?;
        
        Ok(MtResult {
            translation: result.response.trim().to_string(),
            confidence: None,
            alternatives: Vec::new(),
            provider: format!("Ollama ({})", self.model),
        })
    }
    
    async fn translate_batch(
        &self,
        texts: &[&str],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<MtResult>, MtError> {
        // Ollama doesn't support batch, so we parallelize
        let futures: Vec<_> = texts
            .iter()
            .map(|text| self.translate(text, source_lang, target_lang))
            .collect();
        
        futures::future::try_join_all(futures).await
    }
    
    fn supports_language_pair(&self, _source: &str, _target: &str) -> bool {
        true  // Depends on model, assume yes
    }
    
    fn requires_api_key(&self) -> bool { false }
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}
```

---

## 11. Voice Profiles & Tone Assessment

### 11.1 Voice Profile Storage

```rust
// src/models/voice_profile.rs (additional implementation)

impl VoiceProfile {
    /// Generate system prompt for AI tone assessment
    pub fn to_ai_prompt(&self) -> String {
        let traits_str = self.traits.join(", ");
        let avoid_str = self.avoid.join(", ");
        
        let mut prompt = format!(
            "You are assessing whether a translation matches the voice profile '{}'.\n\n",
            self.name
        );
        
        prompt.push_str(&format!("Voice type: {:?}\n", self.profile_type));
        prompt.push_str(&format!("Character traits: {}\n", traits_str));
        
        if !self.avoid.is_empty() {
            prompt.push_str(&format!("Should avoid: {}\n", avoid_str));
        }
        
        if !self.reference_lines.is_empty() {
            prompt.push_str("\nReference translations in this voice:\n");
            for line in &self.reference_lines {
                prompt.push_str(&format!("  \"{}\" → \"{}\"\n", line.source, line.target));
            }
        }
        
        prompt
    }
}
```

### 11.2 Tone Assessment Service

```rust
// src/commands/voice.rs

use crate::mt::{OpenAiProvider, AnthropicProvider};

#[tauri::command]
pub async fn assess_tone(
    state: State<'_, AppState>,
    source_text: String,
    target_text: String,
    voice_profile_id: String,
    api_key: String,
    provider: String,
) -> Result<ToneAssessment, String> {
    // Get voice profile
    let db = state.db.read().await;
    let profile: VoiceProfile = sqlx::query_as(
        "SELECT * FROM voice_profiles WHERE id = ?"
    )
    .bind(&voice_profile_id)
    .fetch_one(&*db)
    .await
    .map_err(|e| e.to_string())?;
    
    // Build assessment prompt
    let system_prompt = profile.to_ai_prompt();
    
    let user_prompt = format!(
        "Source text: \"{}\"\n\
         Translation: \"{}\"\n\n\
         Rate how well this translation matches the voice profile on a scale of 1-5.\n\
         List any specific issues with the tone.\n\
         Suggest alternative translations if the tone doesn't match.\n\n\
         Respond in JSON format:\n\
         {{\n\
           \"score\": <1-5>,\n\
           \"issues\": [\"issue1\", \"issue2\"],\n\
           \"suggestions\": [\"suggestion1\", \"suggestion2\"]\n\
         }}",
        source_text, target_text
    );
    
    // Call AI API
    let response = match provider.as_str() {
        "openai" => {
            call_openai(&api_key, &system_prompt, &user_prompt).await?
        }
        "anthropic" => {
            call_anthropic(&api_key, &system_prompt, &user_prompt).await?
        }
        _ => return Err("Unknown provider".to_string()),
    };
    
    // Parse response
    let assessment: ToneAssessmentResponse = serde_json::from_str(&response)
        .map_err(|e| format!("Failed to parse AI response: {}", e))?;
    
    Ok(ToneAssessment {
        score: assessment.score,
        issues: assessment.issues,
        suggestions: assessment.suggestions,
    })
}

async fn call_openai(api_key: &str, system: &str, user: &str) -> Result<String, String> {
    let client = reqwest::Client::new();
    
    let response = client
        .post("https://api.openai.com/v1/chat/completions")
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&serde_json::json!({
            "model": "gpt-4",
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ],
            "temperature": 0.3,
        }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    
    let result: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    
    result["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "No content in response".to_string())
}

#[derive(Debug, Deserialize)]
struct ToneAssessmentResponse {
    score: u8,
    issues: Vec<String>,
    suggestions: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ToneAssessment {
    pub score: u8,
    pub issues: Vec<String>,
    pub suggestions: Vec<String>,
}
```

---

## 12. Style References

### 12.1 Reference Storage and Retrieval

```rust
// src/db/style_refs.rs

pub struct StyleRefRepository {
    db: Arc<Database>,
}

impl StyleRefRepository {
    pub async fn create(&self, reference: &StyleReference) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO style_references 
             (id, name, ref_type, source_text, target_text, project_id, 
              project_name, segment_id, document_path, url, note, tags, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&reference.id.to_string())
        .bind(&reference.name)
        .bind(&reference.ref_type.to_string())
        .bind(&reference.source_text)
        .bind(&reference.target_text)
        .bind(&reference.project_id.map(|id| id.to_string()))
        .bind(&reference.project_name)
        .bind(&reference.segment_id.map(|id| id.to_string()))
        .bind(&reference.document_path)
        .bind(&reference.url)
        .bind(&reference.note)
        .bind(&serde_json::to_string(&reference.tags)?)
        .bind(reference.created_at.timestamp())
        .execute(&*self.db)
        .await?;
        
        Ok(())
    }
    
    pub async fn search(&self, query: &StyleRefQuery) -> Result<Vec<StyleReference>, DbError> {
        let mut sql = String::from(
            "SELECT * FROM style_references WHERE 1=1"
        );
        
        if let Some(ref text) = query.text_search {
            sql.push_str(" AND (source_text LIKE ? OR target_text LIKE ? OR note LIKE ?)");
        }
        
        if let Some(ref project_id) = query.project_id {
            sql.push_str(" AND project_id = ?");
        }
        
        if !query.tags.is_empty() {
            // JSON array contains check
            for _ in &query.tags {
                sql.push_str(" AND tags LIKE ?");
            }
        }
        
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        
        let mut q = sqlx::query_as::<_, StyleReferenceRow>(&sql);
        
        if let Some(ref text) = query.text_search {
            let pattern = format!("%{}%", text);
            q = q.bind(&pattern).bind(&pattern).bind(&pattern);
        }
        
        if let Some(ref project_id) = query.project_id {
            q = q.bind(project_id);
        }
        
        for tag in &query.tags {
            q = q.bind(format!("%\"{}\"", tag));
        }
        
        q = q.bind(query.limit.unwrap_or(50) as i32);
        
        let rows: Vec<StyleReferenceRow> = q.fetch_all(&*self.db).await?;
        
        Ok(rows.into_iter().map(Into::into).collect())
    }
    
    pub async fn find_similar(
        &self, 
        source_text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<StyleReference>, DbError> {
        // Use FTS for finding similar references
        let results = sqlx::query_as::<_, StyleReferenceRow>(
            "SELECT sr.* FROM style_references sr
             JOIN style_refs_fts fts ON sr.rowid = fts.rowid
             WHERE style_refs_fts MATCH ?
             ORDER BY rank
             LIMIT 10"
        )
        .bind(source_text)
        .fetch_all(&*self.db)
        .await?;
        
        Ok(results.into_iter().map(Into::into).collect())
    }
}

#[derive(Debug, Clone)]
pub struct StyleRefQuery {
    pub text_search: Option<String>,
    pub project_id: Option<Uuid>,
    pub tags: Vec<String>,
    pub ref_type: Option<StyleRefType>,
    pub limit: Option<usize>,
}
```

---

## 13. Encryption & Sync

### 13.1 Key Management

```rust
// src/crypto/keys.rs

use sodiumoxide::crypto::secretbox;
use sodiumoxide::crypto::pwhash;

pub struct KeyManager {
    master_key: Option<secretbox::Key>,
}

impl KeyManager {
    pub fn new() -> Self {
        sodiumoxide::init().expect("Failed to initialize sodiumoxide");
        Self { master_key: None }
    }
    
    /// Derive master key from password
    pub fn derive_from_password(&mut self, password: &str, salt: &[u8]) -> Result<(), CryptoError> {
        let mut key = secretbox::Key([0u8; secretbox::KEYBYTES]);
        
        pwhash::derive_key(
            &mut key.0,
            password.as_bytes(),
            &pwhash::Salt::from_slice(salt).ok_or(CryptoError::InvalidSalt)?,
            pwhash::OPSLIMIT_INTERACTIVE,
            pwhash::MEMLIMIT_INTERACTIVE,
        ).map_err(|_| CryptoError::KeyDerivationFailed)?;
        
        self.master_key = Some(key);
        Ok(())
    }
    
    /// Generate new random key
    pub fn generate_key() -> secretbox::Key {
        secretbox::gen_key()
    }
    
    /// Generate new salt
    pub fn generate_salt() -> Vec<u8> {
        pwhash::gen_salt().0.to_vec()
    }
    
    /// Encrypt data with master key
    pub fn encrypt(&self, data: &[u8]) -> Result<EncryptedData, CryptoError> {
        let key = self.master_key.as_ref().ok_or(CryptoError::NoKey)?;
        let nonce = secretbox::gen_nonce();
        let ciphertext = secretbox::seal(data, &nonce, key);
        
        Ok(EncryptedData {
            nonce: nonce.0.to_vec(),
            ciphertext,
        })
    }
    
    /// Decrypt data with master key
    pub fn decrypt(&self, encrypted: &EncryptedData) -> Result<Vec<u8>, CryptoError> {
        let key = self.master_key.as_ref().ok_or(CryptoError::NoKey)?;
        let nonce = secretbox::Nonce::from_slice(&encrypted.nonce)
            .ok_or(CryptoError::InvalidNonce)?;
        
        secretbox::open(&encrypted.ciphertext, &nonce, key)
            .map_err(|_| CryptoError::DecryptionFailed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedData {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}
```

### 13.2 Sync Protocol

```rust
// src/sync/protocol.rs

pub struct SyncManager {
    key_manager: Arc<KeyManager>,
    client: Client,
    endpoint: Option<String>,
}

impl SyncManager {
    /// Sync local changes to remote (E2E encrypted)
    pub async fn push(&self, changes: &[Change]) -> Result<SyncResult, SyncError> {
        let endpoint = self.endpoint.as_ref().ok_or(SyncError::NoEndpoint)?;
        
        // Serialize and encrypt changes
        let data = serde_json::to_vec(changes)?;
        let encrypted = self.key_manager.encrypt(&data)?;
        
        // Send to server
        let response = self.client
            .post(format!("{}/sync/push", endpoint))
            .json(&SyncPushRequest {
                encrypted_data: base64::encode(&serde_json::to_vec(&encrypted)?),
                timestamp: Utc::now().timestamp(),
            })
            .send()
            .await?;
        
        let result: SyncPushResponse = response.json().await?;
        
        Ok(SyncResult {
            pushed: changes.len(),
            server_timestamp: result.timestamp,
        })
    }
    
    /// Pull remote changes (E2E encrypted)
    pub async fn pull(&self, since: i64) -> Result<Vec<Change>, SyncError> {
        let endpoint = self.endpoint.as_ref().ok_or(SyncError::NoEndpoint)?;
        
        let response = self.client
            .get(format!("{}/sync/pull", endpoint))
            .query(&[("since", since.to_string())])
            .send()
            .await?;
        
        let result: SyncPullResponse = response.json().await?;
        
        // Decrypt changes
        let encrypted_bytes = base64::decode(&result.encrypted_data)?;
        let encrypted: EncryptedData = serde_json::from_slice(&encrypted_bytes)?;
        let decrypted = self.key_manager.decrypt(&encrypted)?;
        
        let changes: Vec<Change> = serde_json::from_slice(&decrypted)?;
        
        Ok(changes)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub id: Uuid,
    pub entity_type: EntityType,
    pub entity_id: Uuid,
    pub operation: Operation,
    pub data: serde_json::Value,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EntityType {
    TranslationUnit,
    Term,
    Segment,
    VoiceProfile,
    StyleReference,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Operation {
    Create,
    Update,
    Delete,
}
```

---

## 14. Frontend Architecture

### 14.1 Component Structure

```
src/
├── components/
│   ├── editor/
│   │   ├── Editor.tsx              # Main editor container
│   │   ├── SegmentGrid.tsx         # Segment list
│   │   ├── SegmentRow.tsx          # Individual segment
│   │   ├── SourceCell.tsx          # Source text display
│   │   ├── TargetCell.tsx          # Target text input
│   │   ├── TagRenderer.tsx         # Inline tag display
│   │   └── StatusIndicator.tsx     # Segment status
│   ├── panels/
│   │   ├── TmPanel.tsx             # TM matches panel
│   │   ├── GlossaryPanel.tsx       # Term matches panel
│   │   ├── MtPanel.tsx             # MT suggestions
│   │   ├── QaPanel.tsx             # QA warnings
│   │   ├── NotesPanel.tsx          # Segment notes
│   │   └── VoicePanel.tsx          # Voice profile / tone
│   ├── git/
│   │   ├── GitGraph.tsx            # Visual commit graph
│   │   ├── BranchList.tsx          # Branch sidebar
│   │   ├── CommitNode.tsx          # Single commit in graph
│   │   ├── DiffView.tsx            # Compare versions
│   │   └── MergeDialog.tsx         # Merge confirmation
│   ├── project/
│   │   ├── ProjectList.tsx         # Recent projects
│   │   ├── ProjectSettings.tsx     # Project configuration
│   │   ├── FileTree.tsx            # Project files
│   │   └── AnalysisReport.tsx      # Word count / stats
│   ├── settings/
│   │   ├── SettingsDialog.tsx      # Main settings
│   │   ├── TmSettings.tsx          # TM configuration
│   │   ├── MtSettings.tsx          # MT providers
│   │   ├── QaSettings.tsx          # QA profile
│   │   └── KeyboardSettings.tsx    # Shortcuts
│   └── common/
│       ├── Button.tsx
│       ├── Dialog.tsx
│       ├── Dropdown.tsx
│       ├── Input.tsx
│       ├── Tabs.tsx
│       └── Toast.tsx
├── hooks/
│   ├── useProject.ts               # Project state
│   ├── useSegments.ts              # Segment operations
│   ├── useTm.ts                    # TM operations
│   ├── useGit.ts                   # Git operations
│   ├── useKeyboard.ts              # Keyboard shortcuts
│   └── useAutoSave.ts              # Auto-save logic
├── stores/
│   ├── projectStore.ts             # Zustand project store
│   ├── editorStore.ts              # Editor state
│   ├── uiStore.ts                  # UI state (panels, dialogs)
│   └── settingsStore.ts            # User settings
├── lib/
│   ├── api.ts                      # Tauri IPC client
│   ├── shortcuts.ts                # Keyboard shortcut definitions
│   └── utils.ts                    # Utility functions
└── types/
    └── index.ts                    # TypeScript types
```

### 14.2 Editor Component

```tsx
// src/components/editor/Editor.tsx

import { useEffect, useCallback } from 'react';
import { useParams } from 'react-router-dom';
import { useProjectStore } from '@/stores/projectStore';
import { useEditorStore } from '@/stores/editorStore';
import { useKeyboard } from '@/hooks/useKeyboard';
import { SegmentGrid } from './SegmentGrid';
import { TmPanel } from '../panels/TmPanel';
import { GlossaryPanel } from '../panels/GlossaryPanel';
import { MtPanel } from '../panels/MtPanel';
import { QaPanel } from '../panels/QaPanel';

export function Editor() {
  const { projectId } = useParams<{ projectId: string }>();
  const { project, loadProject } = useProjectStore();
  const { 
    segments, 
    currentSegmentId, 
    setCurrentSegment,
    confirmSegment,
    navigateNext,
    navigatePrev,
  } = useEditorStore();
  
  // Load project on mount
  useEffect(() => {
    if (projectId) {
      loadProject(projectId);
    }
  }, [projectId, loadProject]);
  
  // Keyboard shortcuts
  useKeyboard({
    'Ctrl+Enter': () => confirmSegment(currentSegmentId),
    'Ctrl+Down': navigateNext,
    'Ctrl+Up': navigatePrev,
    'Ctrl+1': () => insertTmMatch(0),
    'Ctrl+2': () => insertTmMatch(1),
    'Ctrl+3': () => insertTmMatch(2),
    'Ctrl+Shift+M': () => insertMtSuggestion(),
  });
  
  const currentSegment = segments.find(s => s.id === currentSegmentId);
  
  return (
    <div className="flex h-screen">
      {/* Main Editor Area */}
      <div className="flex-1 flex flex-col">
        {/* Toolbar */}
        <div className="h-12 border-b flex items-center px-4 gap-2">
          <span className="font-medium">{project?.name}</span>
          <span className="text-sm text-gray-500">
            {segments.filter(s => s.status === 'translated').length} / {segments.length}
          </span>
        </div>
        
        {/* Segment Grid */}
        <div className="flex-1 overflow-auto">
          <SegmentGrid 
            segments={segments}
            currentSegmentId={currentSegmentId}
            onSegmentSelect={setCurrentSegment}
          />
        </div>
      </div>
      
      {/* Right Panels */}
      <div className="w-96 border-l flex flex-col">
        <TmPanel segment={currentSegment} />
        <GlossaryPanel segment={currentSegment} />
        <MtPanel segment={currentSegment} />
        <QaPanel segment={currentSegment} />
      </div>
    </div>
  );
}
```

### 14.3 Git Graph Component

```tsx
// src/components/git/GitGraph.tsx

import { useEffect, useRef, useState } from 'react';
import * as d3 from 'd3';
import dagre from 'dagre';
import { useGit } from '@/hooks/useGit';
import type { GitGraph as GitGraphType, GitCommit, GitBranch } from '@/types';

interface Props {
  projectId: string;
  onCommitSelect: (commit: GitCommit) => void;
}

export function GitGraph({ projectId, onCommitSelect }: Props) {
  const svgRef = useRef<SVGSVGElement>(null);
  const { graph, branches, loading, createBranch, switchBranch } = useGit(projectId);
  const [selectedCommit, setSelectedCommit] = useState<string | null>(null);
  
  useEffect(() => {
    if (!graph || !svgRef.current) return;
    
    const svg = d3.select(svgRef.current);
    svg.selectAll('*').remove();
    
    // Layout with dagre
    const g = new dagre.graphlib.Graph();
    g.setGraph({ rankdir: 'TB', nodesep: 50, ranksep: 50 });
    g.setDefaultEdgeLabel(() => ({}));
    
    // Add nodes
    graph.commits.forEach(commit => {
      g.setNode(commit.id, { 
        label: commit.shortId, 
        width: 80, 
        height: 40,
        commit,
      });
    });
    
    // Add edges
    graph.edges.forEach(edge => {
      g.setEdge(edge.from, edge.to);
    });
    
    dagre.layout(g);
    
    // Get dimensions
    const graphWidth = g.graph().width || 400;
    const graphHeight = g.graph().height || 600;
    
    svg.attr('viewBox', `0 0 ${graphWidth + 100} ${graphHeight + 100}`);
    
    const container = svg.append('g')
      .attr('transform', 'translate(50, 50)');
    
    // Draw edges
    container.selectAll('.edge')
      .data(g.edges())
      .enter()
      .append('path')
      .attr('class', 'edge')
      .attr('d', d => {
        const edge = g.edge(d);
        const points = edge.points;
        return d3.line()
          .x(p => p.x)
          .y(p => p.y)
          .curve(d3.curveBasis)(points);
      })
      .attr('fill', 'none')
      .attr('stroke', '#94a3b8')
      .attr('stroke-width', 2);
    
    // Draw nodes
    const nodes = container.selectAll('.node')
      .data(g.nodes().map(id => g.node(id)))
      .enter()
      .append('g')
      .attr('class', 'node')
      .attr('transform', d => `translate(${d.x}, ${d.y})`)
      .style('cursor', 'pointer')
      .on('click', (event, d) => {
        setSelectedCommit(d.commit.id);
        onCommitSelect(d.commit);
      });
    
    // Node circles
    nodes.append('circle')
      .attr('r', 16)
      .attr('fill', d => {
        const branch = branches.find(b => b.commit.id === d.commit.id);
        if (branch?.isHead) return '#3b82f6';  // Current branch
        if (branch) return '#10b981';  // Branch head
        return '#64748b';  // Regular commit
      })
      .attr('stroke', d => d.commit.id === selectedCommit ? '#000' : 'none')
      .attr('stroke-width', 2);
    
    // Node labels
    nodes.append('text')
      .attr('dy', 4)
      .attr('text-anchor', 'middle')
      .attr('fill', 'white')
      .attr('font-size', '10px')
      .attr('font-family', 'monospace')
      .text(d => d.commit.shortId);
    
    // Branch labels
    nodes.each(function(d) {
      const branch = branches.find(b => b.commit.id === d.commit.id);
      if (branch) {
        d3.select(this)
          .append('text')
          .attr('x', 24)
          .attr('dy', 4)
          .attr('fill', branch.isHead ? '#3b82f6' : '#10b981')
          .attr('font-size', '12px')
          .attr('font-weight', branch.isHead ? 'bold' : 'normal')
          .text(branch.name);
      }
    });
    
    // Commit message on hover
    nodes.append('title')
      .text(d => `${d.commit.shortId}\n${d.commit.message}\n${d.commit.author}`);
    
  }, [graph, branches, selectedCommit, onCommitSelect]);
  
  return (
    <div className="h-full flex flex-col">
      {/* Toolbar */}
      <div className="h-10 border-b flex items-center px-3 gap-2">
        <button
          onClick={() => createBranch('new-version', 'Create new version')}
          className="text-sm px-2 py-1 bg-blue-500 text-white rounded hover:bg-blue-600"
        >
          + New Version
        </button>
        
        {branches.map(branch => (
          <button
            key={branch.name}
            onClick={() => switchBranch(branch.name)}
            className={`text-sm px-2 py-1 rounded ${
              branch.isHead 
                ? 'bg-blue-100 text-blue-700' 
                : 'hover:bg-gray-100'
            }`}
          >
            {branch.name}
          </button>
        ))}
      </div>
      
      {/* Graph */}
      <div className="flex-1 overflow-auto p-4">
        {loading ? (
          <div className="flex items-center justify-center h-full">
            Loading...
          </div>
        ) : (
          <svg ref={svgRef} className="w-full h-full" />
        )}
      </div>
    </div>
  );
}
```

---

## 15. State Management

### 15.1 Zustand Stores

```typescript
// src/stores/editorStore.ts

import { create } from 'zustand';
import { subscribeWithSelector } from 'zustand/middleware';
import { segmentApi, tmApi } from '@/lib/api';
import type { Segment, TmMatch, SegmentStatus } from '@/types';

interface EditorState {
  // State
  segments: Segment[];
  currentSegmentId: string | null;
  tmMatches: TmMatch[];
  mtSuggestion: string | null;
  isLoading: boolean;
  isDirty: boolean;
  
  // Actions
  loadSegments: (projectId: string, fileId?: string) => Promise<void>;
  setCurrentSegment: (id: string) => void;
  updateSegmentTarget: (id: string, target: string) => void;
  confirmSegment: (id: string, addToTm?: boolean) => Promise<void>;
  navigateNext: () => void;
  navigatePrev: () => void;
  fetchTmMatches: (segment: Segment) => Promise<void>;
  fetchMtSuggestion: (segment: Segment) => Promise<void>;
  insertMatch: (match: TmMatch) => void;
}

export const useEditorStore = create<EditorState>()(
  subscribeWithSelector((set, get) => ({
    segments: [],
    currentSegmentId: null,
    tmMatches: [],
    mtSuggestion: null,
    isLoading: false,
    isDirty: false,
    
    loadSegments: async (projectId, fileId) => {
      set({ isLoading: true });
      try {
        const segments = await segmentApi.getAll(projectId, fileId);
        set({ segments, isLoading: false });
        
        // Auto-select first untranslated segment
        const firstUntranslated = segments.find(s => s.status === 'untranslated');
        if (firstUntranslated) {
          get().setCurrentSegment(firstUntranslated.id);
        }
      } catch (error) {
        set({ isLoading: false });
        throw error;
      }
    },
    
    setCurrentSegment: (id) => {
      set({ currentSegmentId: id, tmMatches: [], mtSuggestion: null });
      
      const segment = get().segments.find(s => s.id === id);
      if (segment) {
        // Fetch TM matches and MT in parallel
        get().fetchTmMatches(segment);
        get().fetchMtSuggestion(segment);
      }
    },
    
    updateSegmentTarget: (id, target) => {
      set(state => ({
        segments: state.segments.map(s =>
          s.id === id
            ? { ...s, target: { text: target, inlineTags: s.target?.inlineTags || [] } }
            : s
        ),
        isDirty: true,
      }));
    },
    
    confirmSegment: async (id, addToTm = true) => {
      const segment = get().segments.find(s => s.id === id);
      if (!segment?.target) return;
      
      try {
        const updated = await segmentApi.confirm(id, addToTm);
        
        set(state => ({
          segments: state.segments.map(s => s.id === id ? updated : s),
          isDirty: false,
        }));
        
        // Auto-navigate to next untranslated
        get().navigateNext();
      } catch (error) {
        throw error;
      }
    },
    
    navigateNext: () => {
      const { segments, currentSegmentId } = get();
      const currentIndex = segments.findIndex(s => s.id === currentSegmentId);
      
      // Find next untranslated, or just next segment
      const nextUntranslated = segments
        .slice(currentIndex + 1)
        .find(s => s.status === 'untranslated');
      
      if (nextUntranslated) {
        get().setCurrentSegment(nextUntranslated.id);
      } else if (currentIndex < segments.length - 1) {
        get().setCurrentSegment(segments[currentIndex + 1].id);
      }
    },
    
    navigatePrev: () => {
      const { segments, currentSegmentId } = get();
      const currentIndex = segments.findIndex(s => s.id === currentSegmentId);
      
      if (currentIndex > 0) {
        get().setCurrentSegment(segments[currentIndex - 1].id);
      }
    },
    
    fetchTmMatches: async (segment) => {
      try {
        const matches = await tmApi.getMatches({
          segmentId: segment.id,
          sourceText: segment.source.text,
          sourceLang: 'en',  // Would get from project
          targetLang: 'ja',
          context: {
            precedingSource: get().getPrecedingSource(segment.id),
            followingSource: get().getFollowingSource(segment.id),
            projectId: segment.projectId,
            includeClientTm: true,
            fuzzyThreshold: 75,
            maxResults: 10,
          },
        });
        
        set({ tmMatches: matches });
      } catch (error) {
        console.error('Failed to fetch TM matches:', error);
      }
    },
    
    fetchMtSuggestion: async (segment) => {
      // Implementation
    },
    
    insertMatch: (match) => {
      const { currentSegmentId } = get();
      if (!currentSegmentId) return;
      
      get().updateSegmentTarget(currentSegmentId, match.tu.targetText);
    },
    
    // Helper to get context
    getPrecedingSource: (segmentId: string) => {
      const { segments } = get();
      const index = segments.findIndex(s => s.id === segmentId);
      return index > 0 ? segments[index - 1].source.text : undefined;
    },
    
    getFollowingSource: (segmentId: string) => {
      const { segments } = get();
      const index = segments.findIndex(s => s.id === segmentId);
      return index < segments.length - 1 ? segments[index + 1].source.text : undefined;
    },
  }))
);

// Subscribe to current segment changes for side effects
useEditorStore.subscribe(
  state => state.currentSegmentId,
  (currentSegmentId) => {
    // Could trigger analytics, etc.
  }
);
```

---

## 16. Performance Requirements

### 16.1 Targets

| Operation | Target | Notes |
|-----------|--------|-------|
| TM exact match (500K TUs) | < 50ms | Hash-based lookup |
| TM fuzzy match (500K TUs) | < 200ms | Limited candidate set |
| File parse (10MB DOCX) | < 5s | Streaming parser |
| Segment navigation | < 16ms | 60fps UI |
| Git graph render (1000 commits) | < 100ms | Virtual scrolling |
| App startup (cold) | < 3s | Lazy load non-critical |
| Memory usage (idle) | < 200MB | Efficient data structures |
| Memory usage (500K TM loaded) | < 1GB | Indexed, not full load |

### 16.2 Optimization Strategies

```rust
// TM Performance: Use hash index for exact matches
// Only load full TU data when needed

// Segment Grid: Virtual scrolling
// Only render visible segments

// Git Graph: Limit commits loaded
// Paginate on scroll

// File Parsing: Stream-based
// Don't load entire file into memory

// State Updates: Batch React updates
// Use Zustand subscribeWithSelector
```

---

## 17. Security Considerations

### 17.1 Threat Model

| Threat | Mitigation |
|--------|------------|
| API key exposure | Encrypted storage, never logged |
| TM data leakage | Local storage, E2E encrypted sync |
| Malicious files | Sandboxed parsing, input validation |
| XSS in webview | CSP headers, sanitized rendering |
| Local file access | Tauri permissions, scoped access |

### 17.2 API Key Storage

```rust
// Store API keys encrypted in SQLite
// Use OS keychain when available (via keyring crate)

pub fn store_api_key(provider: &str, key: &str) -> Result<(), Error> {
    let entry = keyring::Entry::new("housecat", provider)?;
    entry.set_password(key)?;
    Ok(())
}

pub fn get_api_key(provider: &str) -> Result<Option<String>, Error> {
    let entry = keyring::Entry::new("housecat", provider)?;
    match entry.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
```

---

## 18. Testing Strategy

### 18.1 Test Levels

| Level | Tools | Coverage Target |
|-------|-------|-----------------|
| Unit (Rust) | `#[test]`, proptest | 80% core logic |
| Unit (TS) | Vitest | 70% components |
| Integration | Tauri test utils | API contracts |
| E2E | Playwright | Critical paths |

### 18.2 Test Examples

```rust
// src/core/fuzzy.rs

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    
    #[test]
    fn test_exact_match_score_is_one() {
        let matcher = FuzzyMatcher::new(0.7);
        assert_eq!(matcher.score("hello", "hello"), 1.0);
    }
    
    #[test]
    fn test_empty_string_score_is_zero() {
        let matcher = FuzzyMatcher::new(0.7);
        assert_eq!(matcher.score("", "hello"), 0.0);
        assert_eq!(matcher.score("hello", ""), 0.0);
    }
    
    proptest! {
        #[test]
        fn score_is_symmetric(a: String, b: String) {
            let matcher = FuzzyMatcher::new(0.0);
            let score_ab = matcher.score(&a, &b);
            let score_ba = matcher.score(&b, &a);
            // Allow small floating point differences
            prop_assert!((score_ab - score_ba).abs() < 0.01);
        }
        
        #[test]
        fn score_is_bounded(a: String, b: String) {
            let matcher = FuzzyMatcher::new(0.0);
            let score = matcher.score(&a, &b);
            prop_assert!(score >= 0.0 && score <= 1.0);
        }
    }
}
```

```typescript
// src/components/editor/SegmentRow.test.tsx

import { render, screen, fireEvent } from '@testing-library/react';
import { SegmentRow } from './SegmentRow';

describe('SegmentRow', () => {
  const mockSegment = {
    id: '1',
    source: { text: 'Hello world', inlineTags: [] },
    target: null,
    status: 'untranslated',
  };
  
  it('renders source text', () => {
    render(<SegmentRow segment={mockSegment} />);
    expect(screen.getByText('Hello world')).toBeInTheDocument();
  });
  
  it('shows empty target when untranslated', () => {
    render(<SegmentRow segment={mockSegment} />);
    const input = screen.getByRole('textbox');
    expect(input).toHaveValue('');
  });
  
  it('calls onTargetChange when typing', () => {
    const onTargetChange = vi.fn();
    render(<SegmentRow segment={mockSegment} onTargetChange={onTargetChange} />);
    
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Bonjour' } });
    
    expect(onTargetChange).toHaveBeenCalledWith('1', 'Bonjour');
  });
});
```

---

## 19. Build & Distribution

### 19.1 Build Configuration

```toml
# src-tauri/tauri.conf.json

{
  "build": {
    "beforeBuildCommand": "npm run build",
    "beforeDevCommand": "npm run dev",
    "devPath": "http://localhost:5173",
    "distDir": "../dist"
  },
  "bundle": {
    "active": true,
    "targets": ["msi", "dmg", "deb", "appimage"],
    "identifier": "app.housecat",
    "icon": ["icons/icon.ico", "icons/icon.icns", "icons/icon.png"],
    "resources": [],
    "windows": {
      "wix": {
        "language": "en-US"
      }
    }
  },
  "security": {
    "csp": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'"
  }
}
```

### 19.2 CI/CD Pipeline

```yaml
# .github/workflows/release.yml

name: Release

on:
  push:
    tags:
      - 'v*'

jobs:
  build:
    strategy:
      matrix:
        platform: [ubuntu-latest, windows-latest, macos-latest]
    
    runs-on: ${{ matrix.platform }}
    
    steps:
      - uses: actions/checkout@v4
      
      - name: Setup Node
        uses: actions/setup-node@v4
        with:
          node-version: '20'
          
      - name: Setup Rust
        uses: dtolnay/rust-toolchain@stable
        
      - name: Install dependencies (Linux)
        if: matrix.platform == 'ubuntu-latest'
        run: |
          sudo apt-get update
          sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.0-dev
          
      - name: Install npm dependencies
        run: npm ci
        
      - name: Build Tauri app
        uses: tauri-apps/tauri-action@v0
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
        with:
          tagName: v__VERSION__
          releaseName: 'HouseCat v__VERSION__'
          releaseBody: 'See changelog for details.'
          releaseDraft: true
```

---

## 20. Directory Structure

```
housecat/
├── .github/
│   └── workflows/
│       ├── ci.yml
│       └── release.yml
├── src/                          # Frontend (React)
│   ├── components/
│   ├── hooks/
│   ├── stores/
│   ├── lib/
│   ├── types/
│   ├── App.tsx
│   ├── main.tsx
│   └── index.css
├── src-tauri/                    # Backend (Rust)
│   ├── src/
│   │   ├── main.rs
│   │   ├── lib.rs
│   │   ├── commands/
│   │   ├── core/
│   │   ├── parser/
│   │   ├── git/
│   │   ├── db/
│   │   ├── mt/
│   │   ├── crypto/
│   │   └── models/
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── icons/
├── public/
├── tests/
│   ├── e2e/
│   └── integration/
├── docs/
│   ├── PRD.md
│   ├── TDD.md
│   └── architecture/
├── package.json
├── tsconfig.json
├── vite.config.ts
├── tailwind.config.js
└── README.md
```

---

## Document History

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 1.0 | 2026-01-07 | Human + Claude | Initial TDD |

---

*This document provides the technical foundation for HouseCat development. It will evolve as implementation progresses and new requirements emerge.*
