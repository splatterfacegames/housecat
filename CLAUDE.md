# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

HouseCat is a desktop Computer-Assisted Translation (CAT) tool built with Tauri 2.0. It prioritizes translator sovereignty through local-first data storage and protection of proprietary translation memories.

**Tech Stack:**
- Frontend: React 19 + TypeScript 5 + TailwindCSS 4 + Zustand + React Query
- Desktop: Tauri 2.0 (Rust backend, system webview)
- Backend: Rust with Tokio async runtime
- Database: SQLite with FTS5 full-text search
- Version Control: Embedded libgit2 (git2-rs)

## Development Commands

```bash
npm run dev          # Start Vite dev server + Tauri in dev mode
npm run build        # TypeScript compile + Vite build
npm run tauri:dev    # Launch Tauri development environment
npm run tauri:build  # Create production bundle
npm run lint         # ESLint type checking
npm run lint:fix     # Auto-fix linting issues
npm run typecheck    # TypeScript validation (no emit)
```

## Architecture

### High-Level Structure

```
TAURI SHELL (Native Window)
├── FRONTEND (React in WebView) ←→ IPC Bridge ←→ RUST BACKEND
│   ├── React Components (Views, Panels, Modals)
│   ├── Zustand Stores (project, editor, tm, ui, settings)
│   └── TailwindCSS (Google Blue theme)
│
└── RUST BACKEND
    ├── commands/    (40+ Tauri IPC handlers)
    ├── core/        (TM engine, fuzzy matching, QA)
    ├── db/          (SQLite repository pattern)
    ├── parser/      (XLIFF, TMX, DOCX, etc.)
    ├── git/         (Version control via libgit2)
    ├── mt/          (DeepL, OpenAI, Ollama, LM Studio / OpenAI-compatible providers)
    └── crypto/      (ChaCha20-Poly1305 encryption)
```

### Core Concepts

**Dual TM System:**
- **Master TM**: User's career corpus, read-only in projects, protected from export
- **Project TM**: Per-project working memory, optionally exportable
- **Client TM**: Quarantined from client packages, clearly marked in match results

**Match Hierarchy:**
1. 102% (context before + after match)
2. 101% (context before match)
3. 100% exact (Master TM prioritized)
4. Fuzzy (75% default threshold)

### Frontend Organization

```
src/
├── components/      Organized by feature (editor, tm, glossary, git, qa)
├── stores/          Zustand stores with devtools
├── hooks/           Custom hooks (useKeyboardShortcuts, useAutoSave, useTmLookup)
├── lib/             API bindings calling Tauri IPC (projectApi, segmentApi, tmApi)
└── types/           Centralized TypeScript definitions
```

**TypeScript Path Aliases:**
- `@/*` → `src/*`
- `@components/*`, `@hooks/*`, `@stores/*`, `@lib/*`, `@types/*`

### Backend Organization

```
src-tauri/src/
├── commands/        Tauri IPC command handlers (project, segment, tm, git, mt, qa)
├── core/            Business logic (tm_engine, fuzzy, context, qa_engine)
├── db/              Repository pattern (schema, connection, *_repo.rs)
├── parser/          File format parsers (xliff, tmx, tbx, docx, json_i18n, srt)
├── git/             Git operations (repo, branch, commit, diff)
├── mt/              MT provider trait + implementations
├── crypto/          Encryption for sync
└── models/          Data structures (project, segment, translation_unit, glossary)
```

### Data Flow Example (Segment Translation)

```
User types in TargetEditor
→ editorStore updated (optimistic)
→ Debounced IPC: update_segment_target()
→ Rust: segment_repo.update()
→ SQLite transaction
→ Response to frontend
```

## Extending the Codebase

**Adding a Tauri Command:**
1. Add handler in `src-tauri/src/commands/<module>.rs`
2. Register command in `src-tauri/src/main.rs` invoke_handler
3. Add TypeScript binding in `src/lib/<module>Api.ts`
4. Update Zustand store if needed

**Adding a File Format Parser:**
1. Create parser in `src-tauri/src/parser/`
2. Implement common traits from `parser/common.rs`
3. Add to file import commands

**Adding an MT Provider:**
1. Implement `MtProvider` trait in `src-tauri/src/mt/`
2. Add to provider registry

## Database

SQLite with 13 tables including FTS5 for concordance search. Key tables:
- `translation_memories`, `translation_units` (TM system)
- `projects`, `segments` (Project data)
- `glossaries`, `glossary_entries` (Terminology)
- `tu_fts` (Full-text search virtual table)

Schema defined in `src-tauri/src/db/schema.rs`. Indexing uses hash-based lookups for exact matches and context matching.

## Key Documentation

- **PRD.md**: Product requirements, philosophy, roadmap
- **TDD.md**: Technical design, API specs, security model
