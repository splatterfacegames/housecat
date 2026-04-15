# HouseCat - Claude Continuation Prompt

## Project Overview
HouseCat is a **web-based CAT (Computer-Assisted Translation) tool** for independent translators. It was pivoted from a Tauri desktop app to a web app with multi-user support.

**Core Philosophy:** Efficiency gains should help translators earn more, not be used to justify lower rates.

## Architecture

```
HouseCat/
├── housecat/           # React frontend (was Tauri, now web)
│   ├── src/
│   │   ├── components/     # React components
│   │   ├── stores/         # Zustand stores (auth, projects, settings, ui)
│   │   ├── lib/api.ts      # HTTP API client (replaces Tauri invoke)
│   │   └── types/          # TypeScript types
│   └── package.json
│
└── housecat-server/    # Express + SQLite backend
    ├── src/
    │   ├── routes/         # API routes (auth, projects, tm, glossaries, settings)
    │   ├── db/             # Database schema & connection
    │   └── middleware/     # Auth middleware
    └── package.json
```

## Current State (As of last session)

### ✅ Working:
- **Backend:** Express server with SQLite, JWT auth, multi-tenant schema
- **Frontend:** React with polished UI (design system implemented)
- **Auth:** Register/login with modal UI
- **Projects API:** CRUD operations, file import (basic text segmentation)
- **UI Polish:** Design system with proper spacing, shadows, colors, animations
- **Landing page:** Professional hero section with features

### 🔄 Partially Working:
- Project list view displays correctly
- Settings API exists but UI may need work
- TM/Glossary APIs exist but UI needs implementation

### ❌ Not Yet Implemented:
- **Editor view** - The actual translation interface (most critical!)
- **TM fuzzy matching** - Algorithm exists in Rust, needs porting to TS
- **Glossary term highlighting** - Needs UI implementation
- **File export** - Import exists, export doesn't
- **MT integration** - DeepL/OpenAI/Ollama APIs stubbed but not wired
- **QA checks** - Placeholder only
- **Git integration** - Not applicable to web version (was Tauri feature)

## Key Design System (CSS Variables)

Located in `housecat/src/index.css`:

```css
/* Colors */
--n-50 to --n-900        /* Neutral scale */
--p-50 to --p-900        /* Primary (slate blue) */
--a-50 to --a-900        /* Accent (amber) */

/* Semantic */
--bg-primary, --bg-secondary, --bg-elevated
--text-primary, --text-secondary, --text-tertiary
--border-subtle, --border-default
--accent-primary (amber), --accent-secondary (slate)

/* Shadows (layered) */
--shadow-xs, --shadow-sm, --shadow-md, --shadow-lg, --shadow-xl

/* Components */
.btn, .btn-primary, .btn-secondary, .btn-accent, .btn-ghost
.card, .card-interactive
.input
.badge, .badge-success, .badge-warning, .badge-error
.modal, .modal-header, .modal-body, .modal-footer
.progress, .progress-bar
.match-badge, .match-context, .match-exact, .match-fuzzy-*
```

## How to Run

```bash
# 1. Backend (Terminal 1)
cd ~/projects/housecat-server
npm run dev
# Runs on http://localhost:3001

# 2. Frontend (Terminal 2)
cd ~/projects/housecat
cp -r /mnt/d/housecat/src/types src/  # if types need syncing
npm run dev
# Runs on http://localhost:1420

# 3. Open browser
curl http://localhost:1420
```

## Key Files to Know

### Frontend (`housecat/src/`):
- `App.tsx` - Main app with routing logic
- `lib/api.ts` - All API calls (organized by domain: auth, project, segment, tm, etc.)
- `stores/` - Zustand stores for state management
- `components/views/` - Main views (WelcomeView, EditorView, etc.)
- `components/layout/` - Header, Sidebar, StatusBar
- `components/auth/` - LoginModal, RegisterModal
- `components/modals/` - SettingsModal, NewProjectModal

### Backend (`housecat-server/src/`):
- `index.ts` - Express app setup
- `db/schema.ts` - Full SQLite schema with user_id foreign keys
- `routes/auth.ts` - JWT auth (register/login)
- `routes/projects.ts` - Project CRUD + file import
- `routes/tm.ts` - Translation Memory
- `routes/glossaries.ts` - Glossaries
- `routes/settings.ts` - User settings
- `middleware/auth.ts` - JWT verification

## Critical Next Steps (Priority Order)

### 1. Editor View (MOST IMPORTANT)
The `EditorView.tsx` exists but is likely empty or placeholder. This is the main translation interface. It should:
- Show segments in a list
- Display source text (read-only)
- Editable target text area
- Show TM matches sidebar
- Show glossary hints
- Segment navigation (next/prev, keyboard shortcuts)
- Status indicators (draft/translated/reviewed/approved)

**Reference:** Look at the original Tauri codebase in `/mnt/d/housecat/` for component structure ideas.

### 2. TM Matching
The backend has `translation_units` table. Need to implement:
- Fuzzy string matching algorithm (Levenshtein distance or similar)
- Context matching (101/102% matches based on preceding/following segments)
- API endpoint to search TM for matches given source text

### 3. File Format Support
Currently only does basic text splitting. Need:
- XLIFF parser (import/export)
- PO/MO file support
- JSON i18n support
- DOCX (if ambitious)

### 4. Real-time Collaboration (Optional)
The schema supports multi-user but no real-time sync. Could add:
- WebSocket for live cursor positions
- Operational transforms for concurrent editing
- Or just periodic auto-save with conflict resolution

## Testing Credentials
- Email: `test@example.com`
- Password: `password123`

## Design Principles to Maintain

1. **Dense UI** - Translators want to see many segments at once
2. **Keyboard shortcuts** - Everything should be keyboard accessible
3. **Clear visual hierarchy** - Status colors, match percentages, etc.
4. **Professional polish** - No generic Material Design, custom styling
5. **Fast feedback** - Auto-save, instant TM lookup

## Common Issues

1. **"Failed to fetch"** - Backend not running or CORS issue
2. **Types out of sync** - Frontend types may differ from backend, check both
3. **Database locked** - SQLite WAL mode should handle this, but restart server if stuck

## Useful Commands

```bash
# Check if servers are running
lsof -ti:3001  # backend
lsof -ti:1420  # frontend

# Kill and restart
pkill -f nodemon; pkill -f vite

# Test backend API
curl http://localhost:3001/health
curl -X POST http://localhost:3001/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"email":"test@example.com","password":"password123"}'
```

## Notes

- The frontend was originally a Tauri app - some components may still reference Tauri APIs. Replace with HTTP calls via `lib/api.ts`
- Git integration was removed (was Tauri-specific) - consider adding back as server-side feature if needed
- File storage is currently in SQLite (original_content column) - for large files consider S3-compatible storage
- MT providers (DeepL, OpenAI) currently call from frontend directly - consider proxying through backend to hide API keys

---

**Start by implementing the EditorView - that's the core value of the app.**
