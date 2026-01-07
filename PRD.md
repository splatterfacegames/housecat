# HouseCat - Product Requirements Document

## Computer-Assisted Translation Tool for Independent Localizers

**Version:** 1.0  
**Last Updated:** January 7, 2026  
**Status:** Draft  

---

## Table of Contents

1. [Executive Summary](#1-executive-summary)
2. [Problem Statement](#2-problem-statement)
3. [Target Users](#3-target-users)
4. [Product Vision & Philosophy](#4-product-vision--philosophy)
5. [Core Principles](#5-core-principles)
6. [Feature Requirements](#6-feature-requirements)
7. [Technical Architecture](#7-technical-architecture)
8. [User Stories](#8-user-stories)
9. [Success Metrics](#9-success-metrics)
10. [Competitive Analysis](#10-competitive-analysis)
11. [Business Model](#11-business-model)
12. [Risks & Mitigations](#12-risks--mitigations)
13. [Roadmap](#13-roadmap)
14. [Appendix: Research Summary](#14-appendix-research-summary)

---

## 1. Executive Summary

### What We're Building

**HouseCat** is a modern, cross-platform Computer-Assisted Translation (CAT) tool designed specifically for independent localizers and freelance translators. Unlike existing tools that serve Language Service Providers (LSPs) and enterprises, HouseCat prioritizes **translator sovereignty** - the principle that translators should own and control their linguistic assets (translation memories, glossaries, corpora) without being forced to surrender them to clients or intermediaries.

### Why Now

The CAT tool market is dominated by:
- **Expensive enterprise tools** (Trados $408-695/yr, memoQ €620+, Phrase $1,045+/mo) designed for LSPs
- **Cloud platforms** (Smartcat, MateCat) that store translator TMs on company servers
- **Outdated free tools** (OmegaT) with poor UX and limited features

None of these tools prioritize the independent translator's need to:
- Build proprietary translation memories as career assets
- Work with commercial clients without surrendering intellectual property
- Maintain data sovereignty and privacy
- Access modern features (real-time collaboration, AI/MT integration) without cloud dependency

### Key Differentiators

| Feature | HouseCat | Existing Tools |
|---------|----------|----------------|
| **TM Ownership** | Local-first, translator owns | Cloud-stored, LSP-accessible |
| **Architecture** | Offline-first + optional sync | Cloud-only OR desktop-only |
| **Pricing** | 100% free, open source | Expensive or cloud-dependent |
| **Philosophy** | Translator sovereignty | LSP/enterprise focused |
| **UX** | Modern, 2025 standards | Legacy interfaces |

---

## 2. Problem Statement

### The TM Extraction Problem

Language Service Providers systematically extract value from freelance translators through translation memory accumulation:

```
THE EXPLOITATION CYCLE:

1. LSP sends project with empty/minimal TM
   ↓
2. Translator builds TM through their labor
   ↓
3. LSP requires return package WITH TM
   ↓
4. LSP accumulates translator's work into corporate TM
   ↓
5. Future projects: "75% fuzzy = 40% pay rate"
   (Using translator's OWN work against them)
   ↓
6. Eventually: "We don't need you anymore"
   (TM is "good enough" + MTPE is cheaper)
```

### Current Tools Are Complicit

| Tool | Problem |
|------|---------|
| **Trados** | SDLRPX packages require TM return by design |
| **memoQ** | memoQ Server means LSP owns everything |
| **Phrase/XTM** | Cloud TMs accessible to organization admins |
| **Smartcat** | All TMs stored on Smartcat servers |
| **MateCat** | TMs stored on Translated's servers, contribute to MyMemory |

### User Pain Points (from Research)

| Pain Point | Frequency | Source |
|------------|-----------|--------|
| High software costs | Very High | ProZ forums, Reddit |
| TM ownership concerns | High | Translator communities |
| Forced cloud dependency | High | Privacy-conscious users |
| Dated user interfaces | Medium | All user reviews |
| Steep learning curves | Medium | New translator feedback |
| No real-time collaboration | Medium | Team translators |
| Crashes and instability | Medium | Trados 2024, memoQ TM+ users |

---

## 3. Target Users

### Primary: Independent Localizers

**Profile:**
- Freelance translators working through LSPs (but want out)
- Or already working directly with some clients
- 1-10 years experience
- Translate 50,000-500,000 words/year
- Work in 1-3 language pairs
- Tired of LSPs taking 50-70% and extracting their TMs
- Building toward independence

**Needs:**
- Build proprietary TM corpus as career investment
- Keep corpus SECRET from LSPs
- Work with commercial clients without IP surrender
- Eventually go direct, cut out middlemen
- Professional tools that don't cost a fortune
- Cross-platform (Windows, Mac, Linux)
- Offline capability (no cloud snooping)

**Current Situation:**
- Using Trados (expensive, LSP-favoring, extracts TMs)
- Or OmegaT (free but dated, no protection features)
- Or Smartcat (free but cloud-dependent, LSP-aligned)
- Giving away their TMs in return packages
- Watching LSPs use their work to depress rates
- Feeling trapped in the LSP ecosystem

### Secondary: Small Translation Teams

**Profile:**
- 2-5 translators collaborating
- Shared TMs within trusted team
- May work for same clients
- Need collaboration without LSP overhead

**Needs:**
- Secure TM sharing within team
- Real-time collaboration
- No external cloud dependency
- Self-hostable option

### Explicitly NOT Targeting (Ever)

- **LSPs** - You're the problem, not the customer
- **Enterprise localization teams** - Use Trados, you can afford it
- **Project managers** - This is a translator tool
- **Anyone seeking to extract translator TMs** - Go away

---

## 4. Product Vision & Philosophy

### Vision Statement

> **"Your translations. Your corpus. Your clients."**
>
> HouseCat empowers independent localizers to:
> 1. **Build** proprietary translation databases over their career
> 2. **Protect** these assets from LSP extraction
> 3. **Disintermediate** - work directly with clients, cut out the middleman

### The Bigger Picture

LSPs exist because they provide:
- Client acquisition
- Project management
- Tools and TM infrastructure
- Quality assurance

But they take **50-70% of the rate** for this. And they use YOUR translations to build THEIR assets.

If translators have professional tools and their own TM corpus, the only value LSPs provide is client acquisition. And that's a solvable problem.

**HouseCat's role:** Give translators the infrastructure to go independent. The TM you build over 10 years is worth more than any LSP relationship. Don't give it away.

### Philosophy: Translator Sovereignty

Translator sovereignty means:

1. **Ownership**: Your TM/glossary is YOUR intellectual property
2. **Control**: YOU decide what to share, with whom, when
3. **Portability**: Take your assets anywhere, no vendor lock-in
4. **Privacy**: Your data stays on YOUR devices by default
5. **Independence**: Work with any client without surrendering assets

### Design Principles

| Principle | Implementation |
|-----------|---------------|
| **Local-first** | Data stored locally by default, sync optional |
| **Translator-owned** | No TM extraction, no forced cloud storage |
| **Modern UX** | 2025 interface standards, not 2005 |
| **Open standards** | TMX, XLIFF, TBX - no proprietary lock-in |
| **Affordable** | Free tier for core features, reasonable paid tiers |
| **Cross-platform** | Windows, macOS, Linux, Web |
| **Offline-capable** | Full functionality without internet |
| **Privacy-respecting** | E2E encryption for any cloud features |

---

## 5. Core Principles

### 5.1 The Dual TM System

HouseCat implements a two-tier translation memory system:

```
┌─────────────────────────────────────────────────────────────┐
│  MASTER TM (Career Corpus)                                  │
│  ─────────────────────────────────────────────────────────  │
│  • Your accumulated translations across all projects        │
│  • NEVER automatically shared with clients                  │
│  • READ-ONLY access from project sandboxes                  │
│  • You decide when to add new entries                       │
│  • Stored locally (encrypted if synced)                     │
└─────────────────────────────────────────────────────────────┘
                            │
                            │ One-way lookup
                            ▼
┌─────────────────────────────────────────────────────────────┐
│  PROJECT TM (Per-Client/Per-Project)                        │
│  ─────────────────────────────────────────────────────────  │
│  • Isolated TM for each project                             │
│  • Receives new translations during work                    │
│  • Can be exported to client (YOUR CHOICE)                  │
│  • Can be merged into Master TM (YOUR CHOICE)               │
│  • Client's TM quarantined here                             │
└─────────────────────────────────────────────────────────────┘
```

### 5.2 Package Protection

When working with Trados/memoQ packages from clients:

| Stage | Protection |
|-------|------------|
| **Import** | Client TM quarantined, never mixed with Master |
| **Translation** | Master TM provides matches (read-only lookup) |
| **New segments** | Go to Project TM only |
| **Export** | Return package contains ONLY Project TM (if you choose) |
| **Post-project** | Selectively merge good segments to Master |

### 5.3 Cloud Sync (Optional)

If users choose cloud sync:

- **End-to-end encrypted**: We cannot read your data
- **User holds keys**: Encryption keys never leave your devices
- **Self-host option**: Run your own sync server
- **Device-to-device**: Direct P2P sync without cloud
- **No LSP access**: No "share with organization" feature

### 5.4 Building Your Corpus (Career Asset)

Your translation memory is a **career asset**. Treat it like one.

**What HouseCat enables:**
```
Year 1:   10,000 TUs - Starting out
Year 3:   50,000 TUs - Specialized vocabulary emerging  
Year 5:  150,000 TUs - Domain expertise encoded
Year 10: 500,000 TUs - Decades of knowledge, patterns, terminology
```

This corpus is:
- **Proprietary** - You built it, you own it
- **Secret** - LSPs don't know it exists
- **Valuable** - It's your competitive advantage
- **Portable** - Standard TMX, take it anywhere

**What to tell LSPs:** Nothing. Use their portal if required, but pre-translate locally first. Capture your work back into your corpus. Your Master TM is none of their business.

**Going direct:** Once you have a substantial corpus + direct client relationships, you don't need LSPs. You have:
- Professional tools (HouseCat)
- Your own TM (faster, better quality)
- Domain expertise (encoded in your corpus)
- Direct client trust
- Your own fine-tuned MT model (eventually)

The LSP was just taking 50-70% to provide what you now have yourself.

**The endgame:** A translator with a 500K segment corpus can fine-tune an open model (Gemma, Llama) that produces MT in their style, with their terminology. This model:
- Runs locally (no API costs)
- Is their property
- Encodes years of expertise
- Is invisible to LSPs

HouseCat will provide recipes and tooling to make this accessible.

### 5.5 Match Source Transparency

Every TM match shows its source:

```
┌─────────────────────────────────────────────────────────────┐
│  Match: "The system requires administrator privileges."     │
│  ─────────────────────────────────────────────────────────  │
│  Source: 🏠 Master TM (your corpus)                         │
│  Match: 100% exact                                          │
│  Origin: Project "TechCorp Manual" (2024-03-15)            │
└─────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────┐
│  Match: "The system requires admin privileges."             │
│  ─────────────────────────────────────────────────────────  │
│  Source: 📦 Client TM (quarantined)                         │
│  Match: 95% fuzzy                                           │
│  ⚠️  From client package - not your work                    │
└─────────────────────────────────────────────────────────────┘
```

---

## 6. Feature Requirements

### 6.1 MVP (Minimum Viable Product)

**Target:** 3 months development  
**Goal:** Usable tool for real translation work with core sovereignty features

#### 6.1.1 Translation Memory

| Feature | Priority | Description |
|---------|----------|-------------|
| Dual TM System | P0 | Master TM + Project TM isolation |
| TMX Import/Export | P0 | Industry standard TM exchange |
| Fuzzy Matching | P0 | 50-100% configurable threshold |
| Context Matching | P0 | 101% (one-side) and 102% (both-side) |
| Concordance Search | P0 | Search across all TMs |
| Auto-propagation | P1 | Apply matches to identical segments |
| TM Metadata | P1 | Track origin, date, project per entry |

**Context Matching Algorithm:**
- 101% match: Exact match + preceding segment matches
- 102% match: Exact match + preceding AND following segments match
- Inspired by memoQ ContexTM (best-in-class implementation)

#### 6.1.2 Terminology Management

| Feature | Priority | Description |
|---------|----------|-------------|
| Integrated Glossary | P0 | Terms highlighted in source segment |
| TBX Import/Export | P0 | Standard terminology exchange |
| Quick Term Add | P0 | Add terms without leaving editor |
| Multi-glossary | P1 | Multiple glossaries per project |
| Inflection Recognition | P2 | Match inflected forms |

#### 6.1.3 File Format Support (MVP)

| Format | Priority | Notes |
|--------|----------|-------|
| XLIFF 1.2/2.0 | P0 | Native internal format |
| TMX 1.4b | P0 | TM exchange |
| DOCX | P0 | Microsoft Word |
| XLSX | P0 | Microsoft Excel |
| PPTX | P1 | Microsoft PowerPoint |
| HTML | P0 | Web content |
| JSON | P0 | Localization files |
| PO/POT | P0 | Gettext format |
| TXT | P0 | Plain text |
| SRT | P1 | Subtitles |
| SDLXLIFF | P0 | Trados compatibility |
| MQXLIFF | P1 | memoQ compatibility |

#### 6.1.4 Machine Translation Integration

| Engine | Priority | Notes |
|--------|----------|-------|
| DeepL | P0 | Most requested by translators |
| OpenAI (GPT-4) | P1 | AI-assisted translation |
| Claude | P2 | Alternative LLM |
| Google Translate | P2 | Fallback option |
| Ollama (local) | P1 | Local models, no data leaves machine |
| Custom fine-tuned | P2 | Your own model trained on your TM |

**MT Privacy:**
- All MT requests are per-segment, not full document
- Option to disable MT for sensitive content
- MT usage logged for user awareness
- **Local models (Ollama)**: Zero data leakage, runs on your machine
- **Fine-tuned models**: Your TM → Your model → Your property

#### 6.1.5 Quality Assurance

| Check | Priority | Description |
|-------|----------|-------------|
| Spell Check | P0 | Hunspell integration |
| Tag Verification | P0 | Missing/extra tags |
| Number Consistency | P0 | Source/target number match |
| Terminology | P0 | Glossary term usage |
| Empty Segments | P0 | Untranslated detection |
| Double Spaces | P1 | Formatting issues |
| Punctuation | P1 | End punctuation consistency |
| Length Check | P2 | Character/word limits |
| Regex Rules | P2 | Custom QA patterns |

#### 6.1.6 Editor Interface

| Feature | Priority | Description |
|---------|----------|-------------|
| Segment Grid | P0 | Source/target columns |
| TM Matches Panel | P0 | Show matches with source |
| Glossary Panel | P0 | Term suggestions |
| MT Panel | P0 | Machine translation |
| QA Warnings | P0 | Inline and panel |
| Keyboard Shortcuts | P0 | Trados/memoQ-compatible |
| Filter Segments | P0 | By status, QA, search |
| Search/Replace | P0 | Project-wide |
| Tag Handling | P0 | Visual tags, insert/delete |
| Dark Mode | P1 | Eye strain reduction |
| Customizable Layout | P1 | Panels arrangement |

#### 6.1.7 Package Handling

| Feature | Priority | Description |
|---------|----------|-------------|
| SDLPPX Import | P0 | Trados packages |
| SDLRPX Export | P0 | Return packages |
| TM Quarantine | P0 | Client TM isolation |
| Selective Export | P0 | Choose what to include |
| MQXLZ Support | P1 | memoQ packages |

#### 6.1.8 Platform Support (MVP)

| Platform | Priority | Technology |
|----------|----------|------------|
| Windows | P0 | Desktop app (portable, no install) |
| macOS | P0 | Desktop app (portable, no install) |
| Linux | P0 | Desktop app (portable, no install) |
| Web | P1 | React (limited features) |
| Docker | P1 | Self-hosted sync server |

**Desktop Technology Decision: Tauri vs Electron**

| Factor | Tauri | Electron |
|--------|-------|----------|
| Binary size | ~10-15MB | ~150-200MB |
| RAM usage | ~50-100MB | ~200-500MB |
| Backend | Rust (fast TM engine) | Node.js |
| Ecosystem | Growing | Massive |
| Security | Smaller attack surface | Chromium surface |

**Recommendation:** Tauri for smaller size and Rust backend performance, but Electron is viable alternative if faster initial development needed.

**Portable Distribution:**
- Single executable, no installation required
- Can run from USB drive
- All data stored in user-specified location
- No admin rights needed

---

### 6.2 Version 1.0

**Target:** 6 months from MVP  
**Goal:** Feature-complete for professional use

#### 6.2.1 Visual Version Control (GitKraken for Translations)

**The killer feature.** A beautiful, visual interface for branching, merging, and history - designed for translators, not programmers.

**Why This Matters:**

Translators need version control but shouldn't need to learn Git:
- "Let me try a different approach" → create branch
- "Client wants it more formal" → branch, experiment, compare
- "That was better before" → rollback
- "Reviewer has suggestions" → review branch, merge if good
- "What if completely different tone?" → experiment safely

**No other CAT tool has this.**

**Visual Interface (GitKraken-inspired):**

```
┌─────────────────────────────────────────────────────────────────────┐
│  Project: GameCo RPG DLC                                            │
│  ─────────────────────────────────────────────────────────────────  │
│                                                                     │
│  ┌─ main ─────────────────────────────────────────────────────┐    │
│  │                                                             │    │
│  ◉ Initial translation (Tuesday 2pm)                          │    │
│  │                                                             │    │
│  ◉ Completed Chapter 1 (Tuesday 6pm)                          │    │
│  │                                                             │    │
│  ├──────┬─────────────────────────────────────────────────────│    │
│  │      │                                                      │    │
│  │      ◉ try-casual-mickey (branch)                          │    │
│  │      │  "Testing more casual tone for Mickey"              │    │
│  │      │                                                      │    │
│  │      ◉ Adjusted 12 segments                                │    │
│  │      │                                                      │    │
│  │   ┌──┴─► [Compare] [Merge] [Delete Branch]                 │    │
│  │   │                                                         │    │
│  ◉◄──┘ Merged casual-mickey (Wednesday 10am)                  │    │
│  │      ✓ "Client approved casual approach"                   │    │
│  │                                                             │    │
│  ├──────┬─────────────────────────────────────────────────────│    │
│  │      │                                                      │    │
│  │      ◉ reviewer-suggestions (branch)                       │    │
│  │      │  "Suggestions from Sarah"                           │    │
│  │      │                                                      │    │
│  │      ◉ 5 segments modified                                 │    │
│  │         [Review Changes] [Merge] [Request Changes]         │    │
│  │                                                             │    │
│  ◉ Current working state                                       │    │
│     └─► YOU ARE HERE                                           │    │
│                                                                     │
│  [+ New Branch]  [↺ Rollback]  [🔍 Search History]             │
└─────────────────────────────────────────────────────────────────────┘
```

**Core Concepts (Translator-Friendly Names):**

| Git Term | HouseCat Term | Description |
|----------|---------------|-------------|
| Branch | Version | "Try a different approach" |
| Commit | Checkpoint | "Save current state" |
| Merge | Accept Changes | "Use this version" |
| Diff | Compare | "See what's different" |
| Checkout | Switch To | "Work on this version" |
| Revert | Rollback | "Go back to this point" |
| Conflict | Overlap | "Same segment changed differently" |

**Features:**

| Feature | Description |
|---------|-------------|
| **Visual Tree** | See all versions as visual graph |
| **One-Click Branch** | "Try different approach" button |
| **Side-by-Side Compare** | See two versions segment by segment |
| **Smart Merge** | Auto-merge non-conflicting changes |
| **Conflict Resolution** | Visual picker for overlapping changes |
| **Checkpoint Comments** | Note why you made changes |
| **Time Travel** | Browse any point in history |
| **Branch from Anywhere** | Start experiment from any checkpoint |
| **Rollback Safety** | Nothing is ever truly deleted |

**Common Workflows:**

**1. Experimenting with Tone:**
```
Working on main
    │
    └─► "What if Mickey was more sarcastic?"
        │
        └─► Create branch "sarcastic-mickey"
            │
            ├─► Modify segments
            │
            ├─► Compare with main
            │
            └─► Client likes it? Merge. Doesn't? Delete branch.
```

**2. Client Revision Request:**
```
Delivered v1 (checkpoint on main)
    │
    └─► Client: "Can you make it more formal?"
        │
        └─► Create branch "formal-revision"
            │
            ├─► Make changes
            │
            ├─► Client approves
            │
            └─► Merge to main, deliver v2
```

**3. Reviewer Collaboration:**
```
Your translation (main)
    │
    └─► Reviewer creates branch "review-notes"
        │
        ├─► Makes suggestions
        │
        └─► You review their changes
            │
            ├─► Accept all → Merge
            ├─► Accept some → Cherry-pick
            └─► Discuss → Comments on specific changes
```

**4. Recovering from Mistakes:**
```
Checkpoint: "Good state" (Tuesday)
    │
    ├─► Many changes (Wednesday)
    │
    ├─► Realize: "Tuesday was better"
    │
    └─► Rollback to Tuesday checkpoint
        │
        └─► Branch from there, try again
```

**UI Principles:**

| Principle | Implementation |
|-----------|----------------|
| **No Git Knowledge Required** | All actions via visual interface |
| **Safe by Default** | Can't lose work, always recoverable |
| **Visual First** | Graph view, not text log |
| **Plain Language** | "Versions" not "branches" |
| **One-Click Actions** | Branch, compare, merge = single click |
| **Inline Explanations** | Tooltips explain what each action does |

**Under the Hood:**
- **Embedded Git** via `git2-rs` (Rust bindings to libgit2)
- No system Git installation required
- User never sees Git, never types commands
- All operations via visual UI
- Portable - works on any machine
- Local-first (no server required)
- Can sync branches across devices (E2E encrypted)

**Technical Implementation:**

```rust
// Using git2-rs (libgit2 Rust bindings)
use git2::{Repository, Signature, BranchType};

// Every project is a Git repo (invisible to user)
pub fn init_project(path: &Path) -> Result<Repository> {
    let repo = Repository::init(path)?;
    // Initial commit with project setup
    create_checkpoint(&repo, "Project created")?;
    Ok(repo)
}

// "Create Version" = git branch
pub fn create_version(repo: &Repository, name: &str) -> Result<Branch> {
    let head = repo.head()?.peel_to_commit()?;
    repo.branch(name, &head, false)
}

// "Save Checkpoint" = git commit  
pub fn save_checkpoint(repo: &Repository, message: &str) -> Result<Oid> {
    let sig = Signature::now("HouseCat", "local@housecat")?;
    let tree_id = repo.index()?.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let parent = repo.head()?.peel_to_commit()?;
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])
}

// "Compare Versions" = git diff
pub fn compare_versions(repo: &Repository, v1: &str, v2: &str) -> Result<Diff> {
    let tree1 = repo.revparse_single(v1)?.peel_to_tree()?;
    let tree2 = repo.revparse_single(v2)?.peel_to_tree()?;
    repo.diff_tree_to_tree(Some(&tree1), Some(&tree2), None)
}
```

**Why libgit2 (via git2-rs):**

| Factor | Benefit |
|--------|---------|
| **Embedded** | No external dependencies |
| **Portable** | Works on Windows/Mac/Linux without Git installed |
| **Proven** | Powers GitHub Desktop, VS Code, GitKraken |
| **Rust bindings** | Native integration with Tauri backend |
| **Full featured** | Branch, merge, diff, history - everything |
| **No CLI** | Pure library calls, no shell commands |

**User sees:** Beautiful visual interface
**Under the hood:** Rock-solid Git operations

#### 6.2.2 Real-Time Collaboration

| Feature | Priority | Description |
|---------|----------|-------------|
| Live Co-editing | P0 | Multiple users same project |
| Presence Indicators | P0 | See who's editing what |
| Conflict Resolution | P0 | CRDT-based merging |
| Segment Locking | P1 | Prevent simultaneous edits |
| Comments/Chat | P1 | In-context discussion |

**Collaboration Architecture:**
- Yjs/Automerge for CRDT-based sync
- Optional: direct peer-to-peer or via relay server
- E2E encrypted by default
- No central server required (can self-host)

#### 6.2.2 Additional File Formats

| Format | Priority | Notes |
|--------|----------|-------|
| IDML | P1 | InDesign |
| MIF | P2 | FrameMaker |
| DITA | P2 | Technical documentation |
| Markdown | P1 | Documentation |
| YAML | P1 | Config files |
| RESX | P2 | .NET resources |
| Properties | P2 | Java resources |
| VTT | P1 | Web subtitles |
| XML (generic) | P1 | Configurable filters |
| PDF | P2 | Extract for translation |

#### 6.2.3 Advanced TM Features

| Feature | Priority | Description |
|---------|----------|-------------|
| Fragment Matching | P1 | Sub-segment leverage (CafeTran-style) |
| TM Maintenance | P1 | Deduplicate, clean, merge |
| Big Data TM | P2 | SQLite backend for millions of TUs |
| TM Statistics | P1 | Corpus analytics |
| Auto-learning | P2 | Suggest terms from TM patterns |

#### 6.2.4 Workflow Features

| Feature | Priority | Description |
|---------|----------|-------------|
| Project Templates | P1 | Save/reuse configurations |
| Batch Processing | P1 | Process multiple files |
| Pre-translation | P1 | Apply TM/MT before editing |
| Analysis Reports | P1 | Word counts, leverage |
| Export Reports | P2 | PDF/Excel statistics |

#### 6.2.5 Sync & Backup

| Feature | Priority | Description |
|---------|----------|-------------|
| Device Sync | P1 | Your devices only |
| E2E Encryption | P0 | Zero-knowledge sync |
| Self-host Option | P1 | Docker deployment |
| Local Backup | P1 | Automated backups |
| Version History | P2 | TM entry history |

---

### 6.3 Version 2.0

**Target:** 12 months from MVP  
**Goal:** Advanced features for power users

#### 6.3.1 AI Features

**Critical: Your API Keys Only**

All cloud AI features use YOUR API keys (OpenAI, Anthropic, etc.). Data flows directly from your machine to the provider. HouseCat never sees it, never proxies it, never stores it.

```
Your Machine ──── Your API Key ────► OpenAI/Anthropic
                                          │
                                          ▼
                                     Response
                                          │
Your Machine ◄────────────────────────────┘

HouseCat servers: Not involved. We don't see your data.
```

| Feature | Priority | Description |
|---------|----------|-------------|
| AI Assistant | P1 | Context explanations |
| Terminology Extraction | P1 | Auto-suggest terms |
| Voice Profiles | P1 | Define character/text voices |
| Tone Assessment | P1 | AI checks translation matches voice |
| Style Suggestions | P2 | AI suggests tone improvements |
| Quality Estimation | P2 | Confidence scores |
| Post-editing Suggestions | P2 | Improve MT output |

#### 6.3.2 Voice Profiles & Tone Assessment

For game localization, literary translation, and any content with distinct voices.

**Voice Profiles:**

Define characteristics for characters, speakers, or text types:

```yaml
voices:
  - name: "Mika"
    type: character
    traits:
      - tomboyish
      - energetic
      - uses casual speech
      - drops sentence endings
      - occasional slang
    avoid:
      - formal language
      - keigo (Japanese)
      - long complex sentences
    reference_lines:
      - "Ugh, whatever! Let's just GO already!"
      - "You're totally overthinking this, y'know?"

  - name: "Professor Winters"
    type: character
    traits:
      - formal
      - academic
      - precise vocabulary
      - measured pace
      - dry humor
    avoid:
      - contractions
      - slang
      - emotional outbursts
    reference_lines:
      - "One must consider the implications carefully."
      - "I find your hypothesis... lacking in rigor."

  - name: "UI_Text"
    type: system
    traits:
      - concise
      - imperative mood
      - consistent terminology
    avoid:
      - personality
      - humor
      - ambiguity
```

**Tone Assessment:**

When translating a segment tagged with a voice:

```
┌─────────────────────────────────────────────────────────────┐
│ Source: 「もう関係ないでしょ！」                              │
│ Speaker: Mika (tomboyish, energetic, casual)               │
├─────────────────────────────────────────────────────────────┤
│ Your translation: "It's not relevant anymore."             │
├─────────────────────────────────────────────────────────────┤
│ ⚠️  Tone Assessment:                                        │
│                                                             │
│ Voice match: 2/5 - Too formal for Mika                     │
│                                                             │
│ Issues:                                                     │
│ • "It's not relevant" - too stiff, Mika would be direct   │
│ • Missing energy/emotion from source                       │
│ • No casual markers                                        │
│                                                             │
│ Suggestions:                                                │
│ • "That's got nothing to do with it!"                      │
│ • "So what? Who cares!"                                    │
│ • "That doesn't matter anymore!"                           │
│                                                             │
│ [Apply Suggestion ▾]  [Dismiss]  [Adjust Voice Profile]   │
└─────────────────────────────────────────────────────────────┘
```

**Features:**

| Feature | Description |
|---------|-------------|
| Voice Profile Editor | Create/edit character voices with traits |
| Segment Tagging | Assign voices to segments or ranges |
| Bulk Import | Import voice profiles from spreadsheet/JSON |
| Tone Check on Confirm | Optional check when confirming segment |
| Batch Tone Review | Review all segments for a voice at once |
| Suggestion Accept/Reject | Never auto-applies, always your choice |
| Profile Refinement | Add "good examples" from your translations |

**Use Cases:**
- **Game localization**: Character dialogue consistency
- **Literary translation**: Narrator vs. character voices
- **Marketing**: Brand voice consistency
- **Dubbing/Subtitles**: Character voice matching
- **Technical**: Consistent UI text tone

#### 6.3.3 Style References (Cross-Project Linking)

Link segments to previous translations or external documents to maintain style cohesion across projects.

**The Problem:**
```
"How did I translate Mickey's catchphrase in that project last year?"
"What tone did I use for this client's error messages?"
"I need to match the style from the first book in the series."
```

**Style References:**

```
┌─────────────────────────────────────────────────────────────┐
│ Current Segment:                                            │
│ Source: "Well, here we go again..."                        │
│ Speaker: Mickey                                             │
├─────────────────────────────────────────────────────────────┤
│ 📎 Linked References:                                       │
│                                                             │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 📁 Project: "GameCo RPG - Base Game" (2024)             │ │
│ │ Similar: "Here we go..." → "Aaand here we go..."       │ │
│ │ Note: "Mickey uses drawn-out interjections"            │ │
│ └─────────────────────────────────────────────────────────┘ │
│                                                             │
│ ┌─────────────────────────────────────────────────────────┐ │
│ │ 📄 Doc: "Mickey Voice Guide.pdf" (page 3)               │ │
│ │ "Mickey stretches words when exasperated, uses 'and'   │ │
│ │  as 'aaand', sighs before statements"                  │ │
│ └─────────────────────────────────────────────────────────┘ │
│                                                             │
│ [+ Add Reference]                                           │
└─────────────────────────────────────────────────────────────┘
```

**Reference Types:**

| Type | Description |
|------|-------------|
| **Segment Link** | Link to specific segment in another project |
| **Project Link** | Link to entire project (for context) |
| **Document Link** | Link to external PDF, DOCX, image (style guides) |
| **URL Link** | Link to web resource (wikis, reference pages) |
| **Note** | Free-form text note about style decisions |

**Features:**

| Feature | Description |
|---------|-------------|
| Quick Link | Select text → right-click → "Link to reference" |
| Reference Search | Search past projects by character/term/client |
| Auto-suggestions | "You translated similar segments in Project X" |
| Reference Panel | Dedicated panel showing all linked references |
| Bulk Linking | Link all segments with tag "Mickey" to a style guide |
| Reference Inheritance | New project inherits references from template |
| External Docs | Attach PDFs, images, style guides to project |

**Workflow Example:**

```
1. Working on "GameCo RPG - DLC 2"
2. Segment: Mickey dialogue
3. HouseCat suggests: "3 similar Mickey lines in Base Game"
4. Click to view how you translated them
5. Maintain consistency
6. Optionally link this segment for future reference
```

**Cross-Project Search:**

```
┌─────────────────────────────────────────────────────────────┐
│ 🔍 Search References                                        │
├─────────────────────────────────────────────────────────────┤
│ Query: [Mickey catchphrase        ]                        │
│ Scope: [All Projects ▾]  Character: [Mickey ▾]             │
├─────────────────────────────────────────────────────────────┤
│ Results:                                                    │
│                                                             │
│ 📁 GameCo RPG - Base Game (2024-03)                        │
│    "Here we go!" → "Aaand here we go!"                     │
│    "Whatever!" → "Pffft, whatever!"                        │
│    12 more Mickey segments...                              │
│                                                             │
│ 📁 GameCo RPG - DLC 1 (2024-08)                            │
│    "Let's do this" → "Alright, let's DO this!"            │
│    8 more Mickey segments...                               │
│                                                             │
│ 📄 GameCo - Character Voice Guide.pdf                      │
│    Page 3: Mickey voice description                        │
│    Page 7: Mickey example lines                            │
└─────────────────────────────────────────────────────────────┘
```

**This is your institutional memory.** Years of style decisions, accessible and searchable.

#### 6.3.4 Developer Integrations

| Feature | Priority | Description |
|---------|----------|-------------|
| CLI Tool | P1 | Command-line interface |
| GitHub Integration | P2 | Sync with repos |
| REST API | P1 | Automation support |
| Webhooks | P2 | Event notifications |

#### 6.3.5 Advanced QA

| Feature | Priority | Description |
|---------|----------|-------------|
| LQA Framework | P2 | Quality scoring |
| Custom QA Rules | P1 | Scripted checks |
| QA Profiles | P2 | Per-client settings |
| AI QA | P2 | ML-based quality |

#### 6.3.6 Visual Context

| Feature | Priority | Description |
|---------|----------|-------------|
| In-context Preview | P2 | See layout while translating |
| Screenshot Mapping | P2 | Visual context per segment |
| WYSIWYG Mode | P2 | For supported formats |

#### 6.3.7 Personal MT Models (Fine-tuned on Your Corpus)

The ultimate translator asset: a custom MT model trained on YOUR translations.

**Concept:**
```
Your TM (10 years, 500K segments)
         │
         ▼
   Fine-tuning recipes
         │
         ▼
Personal Gemma/Llama model
         │
         ▼
MT that writes like YOU
```

**What this enables:**
- MT that knows your terminology
- MT that matches your style
- MT that understands your domains
- Runs 100% locally (no API costs, no data leakage)
- YOUR property - as proprietary as your TM

**Implementation:**

| Feature | Priority | Description |
|---------|----------|-------------|
| TM Export for Training | P1 | Export TM in fine-tuning formats |
| Fine-tuning Recipes | P2 | Step-by-step guides for Gemma, Llama, Mistral |
| LoRA/QLoRA Support | P2 | Efficient fine-tuning on consumer hardware |
| Model Integration | P2 | Use your fine-tuned model as MT engine |
| Ollama Integration | P2 | Easy local model hosting |

**Hardware Reality:**
- Fine-tuning: Needs decent GPU (RTX 3080+) or cloud burst (vast.ai ~$1/hr)
- Inference: Can run on CPU or modest GPU with quantization
- Not for everyone, but those who want it should have recipes

**What to tell LSPs about your custom model:** Absolutely nothing. It doesn't exist as far as they know.

**What to tell clients about your efficiency:** Nothing. You deliver quality work on time. How you achieve that is your business. They're paying for expertise, not hours.

#### 6.3.8 Delivery Scheduling (Manage Client Perception)

**The problem:** Your efficiency is invisible. A project that "should" take 3 days but you finish in 3 hours (thanks to your TM + fine-tuned MT) creates awkward optics.

**The reality:**
- Clients pay for QUALITY, not hours
- Your speed IS your expertise (10 years of TM building)
- Doctors don't charge less for fast diagnoses
- But clients don't always see it that way

**Features:**

| Feature | Description |
|---------|-------------|
| Scheduled Delivery | Set delivery date/time in advance |
| Drip-feed Mode | Release files on a schedule |
| "Working on it" Status | Optional status updates to client |
| Local-only Until Release | Project stays local until scheduled delivery |
| Delivery Queue | Queue up multiple projects with staggered delivery |

**How it works:**
```
1. Receive project Monday 9am, "due Friday 5pm"
2. Finish Tuesday 11am (your TM is that good)
3. Schedule delivery for Friday 2pm
4. Project sits locally, encrypted, invisible
5. Friday 2pm: auto-delivery or manual release
6. Client sees professional turnaround, not suspiciously fast
```

**This is not dishonest.** You're delivering quality work on time. The client doesn't need to know your tooling is better than theirs. They're paying for the output, not a timesheet.

#### 6.3.9 Going Direct (LSP Disintermediation)

Features to help translators work directly with clients:

| Feature | Priority | Description |
|---------|----------|-------------|
| Word Count & Analysis | P1 | Professional quotes for clients |
| Simple Invoicing | P2 | Generate invoices from projects |
| Client Profiles | P2 | Track client preferences, TMs, rates |
| Delivery Packaging | P1 | Professional deliverables (not raw files) |
| Project Templates | P1 | Repeat client workflows |

**Philosophy:** We're not building a full business management suite, but we should remove friction from going direct. If a translator needs Trados just to generate a word count quote, that's a barrier to independence.

---

## 7. Technical Architecture

### 7.1 High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────────┐
│                         HouseCat Architecture                        │
├─────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  DESKTOP APP (Tauri Shell)                                          │
│  ┌────────────────────────────────────────────────────────────┐     │
│  │                                                             │     │
│  │   FRONTEND (React + TypeScript in System WebView)          │     │
│  │   ──────────────────────────────────────────────────────   │     │
│  │   • Editor UI (segments, panels, toolbars)                 │     │
│  │   • Version control graph (GitKraken-style)                │     │
│  │   • Voice profile manager                                  │     │
│  │   • Style reference browser                                │     │
│  │   • Settings & preferences                                 │     │
│  │   • All visual components (TailwindCSS)                    │     │
│  │                                                             │     │
│  │   This is just a web app - same as building any React app  │     │
│  │                                                             │     │
│  └──────────────────────────┬─────────────────────────────────┘     │
│                             │ IPC (Tauri Commands)                   │
│  ┌──────────────────────────┴─────────────────────────────────┐     │
│  │                                                             │     │
│  │   BACKEND (Rust)                                           │     │
│  │   ──────────────────────────────────────────────────────   │     │
│  │   ┌─────────────┐ ┌─────────────┐ ┌─────────────┐         │     │
│  │   │  TM Engine  │ │ Git (git2)  │ │ File Parser │         │     │
│  │   │  - fuzzy    │ │ - branch    │ │ - XLIFF     │         │     │
│  │   │  - context  │ │ - merge     │ │ - DOCX      │         │     │
│  │   │  - search   │ │ - history   │ │ - etc.      │         │     │
│  │   └─────────────┘ └─────────────┘ └─────────────┘         │     │
│  │   ┌─────────────┐ ┌─────────────┐ ┌─────────────┐         │     │
│  │   │  QA Engine  │ │  MT Client  │ │  Encryption │         │     │
│  │   │  - spell    │ │ - DeepL API │ │ - libsodium │         │     │
│  │   │  - tags     │ │ - Ollama    │ │ - E2E sync  │         │     │
│  │   │  - rules    │ │ - OpenAI    │ │             │         │     │
│  │   └─────────────┘ └─────────────┘ └─────────────┘         │     │
│  │                                                             │     │
│  └──────────────────────────┬─────────────────────────────────┘     │
│                             │                                        │
│  ┌──────────────────────────┴─────────────────────────────────┐     │
│  │   STORAGE (Local)                                          │     │
│  │   ──────────────────────────────────────────────────────   │     │
│  │   • SQLite - TM, glossaries, project metadata              │     │
│  │   • Git repos - Version history (managed by git2)          │     │
│  │   • File system - Source/target files                      │     │
│  └────────────────────────────────────────────────────────────┘     │
│                                                                      │
│  OPTIONAL: Sync (E2E Encrypted)                                     │
│  ┌────────────────────────────────────────────────────────────┐     │
│  │   • Self-hosted (Docker)                                   │     │
│  │   • P2P (device-to-device)                                 │     │
│  │   • We never see your data                                 │     │
│  └────────────────────────────────────────────────────────────┘     │
│                                                                      │
└─────────────────────────────────────────────────────────────────────┘

ALSO AVAILABLE:
┌─────────────────────────────────────────────────────────────────────┐
│  WEB VERSION (Limited)                                              │
│  • Same React frontend                                              │
│  • Runs in browser (no Rust backend)                               │
│  • Limited features (no local Git, no file system)                 │
│  • Good for quick access, not primary workflow                     │
└─────────────────────────────────────────────────────────────────────┘
```

### 7.2 Technology Stack

**Architecture Overview:**

```
┌─────────────────────────────────────────────────────────────┐
│  Tauri Shell (Native Window)                                │
│  ─────────────────────────────────────────────────────────  │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │  FRONTEND (System WebView)                            │  │
│  │  ─────────────────────────────────────────────────────│  │
│  │  React 19 + TypeScript                                │  │
│  │  TailwindCSS                                          │  │
│  │  ─────────────────────────────────────────────────────│  │
│  │  This is just a web app. All UI lives here:           │  │
│  │  • Editor interface                                   │  │
│  │  • GitKraken-style version control graph              │  │
│  │  • TM/Glossary panels                                 │  │
│  │  • Settings, preferences                              │  │
│  │  • Everything visual                                  │  │
│  └───────────────────────────────────────────────────────┘  │
│                          ↕ IPC (Commands)                   │
│  ┌───────────────────────────────────────────────────────┐  │
│  │  BACKEND (Rust)                                       │  │
│  │  ─────────────────────────────────────────────────────│  │
│  │  • TM engine (fuzzy matching, 500K+ segments)        │  │
│  │  • Git operations (git2-rs/libgit2)                  │  │
│  │  • File parsing (XLIFF, DOCX, etc.)                  │  │
│  │  • SQLite database                                    │  │
│  │  • Encryption (libsodium)                            │  │
│  │  • File system access                                 │  │
│  └───────────────────────────────────────────────────────┘  │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

**Tauri is just the shell.** It provides:
- Native window
- System webview (not bundled Chromium)
- Bridge between frontend (JS) and backend (Rust)
- ~10MB binary (vs Electron's ~150MB)

**The UI is a web app.** React, TypeScript, CSS - same as any web development.

| Layer | Technology | Rationale |
|-------|------------|-----------|
| **Shell** | Tauri 2.0 | Small binary, native window, system webview |
| **Frontend** | React 19 + TypeScript | Modern, componentized - runs in webview |
| **Styling** | TailwindCSS | Rapid development, consistent design |
| **Backend** | Rust | Performance-critical operations |
| **Version Control** | git2-rs (libgit2) | Embedded Git, no installation required |
| **TM Engine** | Rust (custom) | Fuzzy matching at scale |
| **Local Storage** | SQLite (rusqlite) | Embedded, reliable, portable |
| **Real-time Sync** | Yjs (CRDT) | Conflict-free collaboration |
| **Encryption** | libsodium | Industry-standard E2E encryption |
| **File Parsing** | Rust (custom) | Performance, security |

**Why not Electron?**

| Factor | Tauri | Electron |
|--------|-------|----------|
| Binary size | ~10MB | ~150MB+ |
| RAM usage | Lower (system webview) | Higher (Chromium) |
| Backend | Rust (fast) | Node.js |
| UI Development | Same (React/CSS) | Same (React/CSS) |
| Startup time | Faster | Slower |

The UI development experience is identical - we're building a web app either way. Tauri just wraps it more efficiently.

### 7.3 TM Engine Design

```rust
// Core TM data structures

pub struct TranslationUnit {
    pub id: Uuid,
    pub source: String,
    pub target: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub origin: TuOrigin,
    pub metadata: TuMetadata,
}

pub enum TuOrigin {
    MasterTm { project_name: String, date: DateTime<Utc> },
    ProjectTm { project_id: Uuid },
    ClientTm { client_name: String, quarantined: bool },
    Import { file_path: String, date: DateTime<Utc> },
}

pub struct TmMatch {
    pub tu: TranslationUnit,
    pub match_type: MatchType,
    pub score: f32,
    pub source: TmSource,
}

pub enum MatchType {
    Exact,           // 100%
    ContextSingle,   // 101% (preceding match)
    ContextDouble,   // 102% (preceding + following)
    Fuzzy(f32),      // 50-99%
}

pub enum TmSource {
    Master,
    Project,
    ClientQuarantined,
}
```

**Matching Algorithm:**

```rust
pub fn find_matches(
    segment: &Segment,
    master_tm: &TranslationMemory,
    project_tm: &TranslationMemory,
    client_tm: Option<&TranslationMemory>,
    config: &MatchConfig,
) -> Vec<TmMatch> {
    let mut matches = Vec::new();
    
    // 1. Check for context matches (102%, 101%)
    if let Some(context_match) = find_context_match(segment, master_tm) {
        matches.push(context_match);
    }
    
    // 2. Check for exact matches
    matches.extend(find_exact_matches(segment, master_tm, TmSource::Master));
    matches.extend(find_exact_matches(segment, project_tm, TmSource::Project));
    
    // 3. Check for fuzzy matches (if threshold met)
    if config.fuzzy_threshold < 100 {
        matches.extend(find_fuzzy_matches(
            segment, 
            master_tm, 
            config.fuzzy_threshold,
            TmSource::Master
        ));
    }
    
    // 4. Client TM (quarantined, clearly marked)
    if let Some(client) = client_tm {
        matches.extend(
            find_exact_matches(segment, client, TmSource::ClientQuarantined)
        );
    }
    
    // Sort by: context > exact > fuzzy, then by source preference
    matches.sort_by(|a, b| {
        match (&a.match_type, &b.match_type) {
            (MatchType::ContextDouble, _) => Ordering::Less,
            (_, MatchType::ContextDouble) => Ordering::Greater,
            (MatchType::ContextSingle, _) => Ordering::Less,
            (_, MatchType::ContextSingle) => Ordering::Greater,
            _ => b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal)
        }
    });
    
    matches
}
```

### 7.4 File Parser Architecture

```
┌─────────────────────────────────────────────────────────────────────┐
│                      File Parser Pipeline                            │
├─────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  Input File ──► Format Detection ──► Parser Selection               │
│                                            │                         │
│                     ┌──────────────────────┼──────────────────────┐  │
│                     ▼                      ▼                      ▼  │
│              ┌──────────┐          ┌──────────┐          ┌──────────┐│
│              │  XLIFF   │          │   DOCX   │          │   HTML   ││
│              │  Parser  │          │  Parser  │          │  Parser  ││
│              └────┬─────┘          └────┬─────┘          └────┬─────┘│
│                   │                     │                     │      │
│                   └─────────────────────┼─────────────────────┘      │
│                                         ▼                            │
│                            ┌────────────────────┐                    │
│                            │  Internal Format   │                    │
│                            │  (XLIFF 2.0-based) │                    │
│                            └────────────────────┘                    │
│                                         │                            │
│                                         ▼                            │
│                            ┌────────────────────┐                    │
│                            │   Editor / TM      │                    │
│                            │    Processing      │                    │
│                            └────────────────────┘                    │
│                                         │                            │
│                                         ▼                            │
│                            ┌────────────────────┐                    │
│                            │  Export Pipeline   │                    │
│                            │  (Format-specific) │                    │
│                            └────────────────────┘                    │
│                                                                      │
└─────────────────────────────────────────────────────────────────────┘
```

### 7.5 Sync Architecture (E2E Encrypted)

```
┌─────────────────────────────────────────────────────────────────────┐
│                    Sync Architecture (Zero-Knowledge)                │
├─────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  Device A                                     Device B              │
│  ┌──────────────────┐                   ┌──────────────────┐        │
│  │   Local Data     │                   │   Local Data     │        │
│  │   (Plaintext)    │                   │   (Plaintext)    │        │
│  └────────┬─────────┘                   └────────┬─────────┘        │
│           │                                       │                  │
│           ▼                                       ▼                  │
│  ┌──────────────────┐                   ┌──────────────────┐        │
│  │   Encryption     │                   │   Encryption     │        │
│  │   (User's key)   │                   │   (User's key)   │        │
│  └────────┬─────────┘                   └────────┬─────────┘        │
│           │                                       │                  │
│           ▼                                       ▼                  │
│  ┌──────────────────┐                   ┌──────────────────┐        │
│  │   Encrypted      │                   │   Encrypted      │        │
│  │   Blob           │ ◄──── Sync ────► │   Blob           │        │
│  └──────────────────┘                   └──────────────────┘        │
│                                                                      │
│                        ┌──────────────────┐                         │
│                        │   Relay Server   │                         │
│                        │   (Optional)     │                         │
│                        │   ─────────────  │                         │
│                        │   • Sees only    │                         │
│                        │     encrypted    │                         │
│                        │     blobs        │                         │
│                        │   • No keys      │                         │
│                        │   • No plaintext │                         │
│                        └──────────────────┘                         │
│                                                                      │
│  Key Management:                                                     │
│  • Keys generated on user's device                                  │
│  • Keys NEVER leave device (except user backup)                     │
│  • Server cannot decrypt data                                       │
│  • Lost key = lost data (user responsibility)                       │
│                                                                      │
└─────────────────────────────────────────────────────────────────────┘
```

### 7.6 Data Models

#### Project Structure

```
project/
├── project.json              # Project metadata
├── source/                   # Original files
│   ├── document.docx
│   └── ...
├── work/                     # Working files (XLIFF)
│   ├── document.xliff
│   └── ...
├── target/                   # Generated translations
│   ├── document.docx
│   └── ...
├── tm/                       # Project TM
│   └── project.tmx
├── glossary/                 # Project glossary
│   └── project.tbx
└── settings.json             # Project-specific settings
```

#### Database Schema (SQLite)

```sql
-- Translation Memory
CREATE TABLE translation_units (
    id TEXT PRIMARY KEY,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    source_hash TEXT NOT NULL,  -- For fast exact match lookup
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    origin_type TEXT NOT NULL,  -- 'master', 'project', 'client', 'import'
    origin_data TEXT,           -- JSON with origin details
    metadata TEXT               -- JSON with custom metadata
);

CREATE INDEX idx_tu_source_hash ON translation_units(source_hash);
CREATE INDEX idx_tu_source_lang ON translation_units(source_lang);
CREATE INDEX idx_tu_target_lang ON translation_units(target_lang);

-- Glossary
CREATE TABLE terms (
    id TEXT PRIMARY KEY,
    source_term TEXT NOT NULL,
    target_term TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    definition TEXT,
    context TEXT,
    domain TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

-- Projects
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    settings TEXT  -- JSON
);

-- Segments (working data)
CREATE TABLE segments (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id),
    file_path TEXT NOT NULL,
    segment_index INTEGER NOT NULL,
    source_text TEXT NOT NULL,
    target_text TEXT,
    status TEXT NOT NULL,  -- 'untranslated', 'draft', 'translated', 'reviewed', 'locked'
    match_type TEXT,
    match_score REAL,
    match_source TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);
```

---

## 8. User Stories

### 8.1 Core Translation Workflow

**US-001: Open Project Package**
> As an independent translator,  
> I want to open a Trados SDLPPX package from a client,  
> So that I can translate the content while keeping my TM separate.

**Acceptance Criteria:**
- Can import SDLPPX files
- Client's TM is quarantined (not mixed with Master TM)
- Clear visual indication of client TM vs Master TM matches
- Project files extracted and ready for editing

---

**US-002: Translate with Master TM**
> As an independent translator,  
> I want to use my Master TM while translating,  
> So that I can leverage my previous work without sharing it with clients.

**Acceptance Criteria:**
- Master TM provides matches (read-only)
- Matches clearly labeled as "Master TM"
- New translations go to Project TM, not Master TM
- Can manually choose to add entries to Master TM

---

**US-003: Export Return Package**
> As an independent translator,  
> I want to export a return package without my Master TM,  
> So that I can deliver to clients without surrendering my assets.

**Acceptance Criteria:**
- Can create SDLRPX with translated files
- Master TM is NEVER included
- Can optionally include Project TM (checkbox, default OFF)
- Clear summary of what's included before export

---

**US-004: Merge to Master TM**
> As an independent translator,  
> I want to selectively merge project translations to my Master TM,  
> So that I can grow my corpus with quality entries.

**Acceptance Criteria:**
- Can select specific entries to merge
- Can merge entire Project TM
- Duplicates detected and handled
- Merge history tracked

---

### 8.2 TM Management

**US-005: Import Existing TM**
> As a translator switching from another CAT tool,  
> I want to import my TMX files,  
> So that I can bring my career corpus to HouseCat.

**Acceptance Criteria:**
- Can import TMX 1.4b files
- Large TMs (100K+ entries) supported
- Progress indicator for large imports
- Import summary with entry count

---

**US-006: View TM Source**
> As a translator,  
> I want to see where each TM match originated,  
> So that I can trust the quality and ownership of matches.

**Acceptance Criteria:**
- Every match shows source (Master, Project, Client)
- Master TM shows project/date of origin
- Client TM clearly marked as quarantined
- Can filter matches by source

---

### 8.3 Collaboration

**US-007: Collaborate with Trusted Partner**
> As part of a small translation team,  
> I want to collaborate on a project in real-time,  
> So that we can work efficiently without LSP overhead.

**Acceptance Criteria:**
- Can invite specific users to project
- Real-time segment updates
- See who's editing which segment
- Conflict-free merging (CRDT)
- E2E encrypted communication

---

**US-008: Share TM with Team**
> As a team lead,  
> I want to share specific TMs with my team,  
> So that we can maintain consistency without external platforms.

**Acceptance Criteria:**
- Can share selected TMs (not entire Master)
- Recipients clearly identified (no anonymous sharing)
- E2E encrypted transfer
- Can revoke access

---

### 8.4 Privacy & Security

**US-009: Work Offline**
> As a translator with unreliable internet,  
> I want to work completely offline,  
> So that I can translate anywhere without cloud dependency.

**Acceptance Criteria:**
- All core features work offline
- TM/glossary fully available offline
- Changes sync when connection restored
- No feature degradation offline (except MT)

---

**US-010: Sync Across Devices**
> As a translator with multiple workstations,  
> I want to sync my Master TM across my devices,  
> So that I have access to my corpus everywhere.

**Acceptance Criteria:**
- Sync between user's devices only
- E2E encrypted (user holds keys)
- Self-host option available
- No access by third parties (including us)

---

## 9. Success Metrics

### 9.1 Product Metrics

| Metric | Target (6 mo) | Target (12 mo) |
|--------|---------------|----------------|
| Registered Users | 1,000 | 10,000 |
| Monthly Active Users | 300 | 3,000 |
| Projects Created | 5,000 | 50,000 |
| Words Translated | 10M | 100M |
| TM Entries (aggregate) | 1M | 10M |
| Retention (30-day) | 40% | 50% |
| NPS Score | 30 | 50 |

### 9.2 Quality Metrics

| Metric | Target |
|--------|--------|
| Crash Rate | < 0.1% sessions |
| TM Match Speed | < 100ms for 100K TU |
| File Parse Time | < 5s for 10MB file |
| Sync Latency | < 500ms |
| Uptime (sync service) | 99.9% |

### 9.3 Vibes-Based Metrics

- Do translators actually use it?
- Do they recommend it to others?
- Does it respect their data?
- Is the code maintainable?

If yes to all, we're good.

---

## 10. Competitive Analysis

### 10.1 Direct Competitors

| Tool | Strengths | Weaknesses | Our Advantage |
|------|-----------|------------|---------------|
| **OmegaT** | Free, open source | Dated UI, no real-time collab | Modern UX, sovereignty focus |
| **CafeTran** | Affordable, powerful | Small community, Java | Rust performance, web option |
| **Wordfast** | Cross-platform, affordable | No cloud collab | Real-time collaboration |
| **MateCat** | Free, web-based | Cloud-only, TM on servers | Local-first, privacy |
| **Smartcat** | Free tier, modern | Cloud-only, LSP-oriented | Translator sovereignty |

### 10.2 Enterprise Tools (Not Direct Competitors)

| Tool | Why Not Competing | Potential Interop |
|------|-------------------|-------------------|
| **Trados** | Enterprise pricing, LSP-focused | SDLXLIFF, SDLPPX import/export |
| **memoQ** | Enterprise pricing, LSP-focused | MQXLIFF import/export |
| **Phrase** | Enterprise SaaS, LSP-focused | XLIFF import/export |
| **XTM** | Enterprise SaaS | XLIFF import/export |

### 10.3 Positioning Statement

> **For independent localizers** who need professional CAT tools **without surrendering their linguistic assets**, HouseCat is a **translator-sovereignty-focused CAT tool** that **protects your TM ownership while providing modern features**. Unlike Trados/memoQ (expensive, LSP-favoring) or Smartcat/MateCat (cloud-dependent), HouseCat is **100% free, open source, local-first, and designed to empower individual translators**.

---

## 11. Business Model

### 11.1 Philosophy

- **100% Free** - No paid tiers, no subscriptions, no "premium" features
- **Open source** - Trust through transparency
- We don't want your money or your data
- Built by translators, for translators
- Sustainable through community, not commerce

### 11.2 Open Source Model

**License:** AGPLv3 (Affero GPL)
- Ensures derivative works remain open source
- Prevents LSPs from creating closed forks that exploit translators
- Allows commercial use with source disclosure requirement

**Everything is Free:**
- Core CAT tool (editor, TM engine, file parsers, QA)
- Desktop application (portable, no install required)
- All file format support
- All MT integrations (bring your own API keys)
- Real-time collaboration
- Self-hosted sync server
- Docker images
- API and CLI tools

**Why AGPLv3:**
- Stronger than MIT/Apache for protecting community
- If an LSP modifies HouseCat, they must share changes
- Prevents "embrace, extend, extinguish"
- Keeps the tool free for translators forever

### 11.3 Sustainability Model

**Reality check:** This is an AI-developed open source project. Costs are minimal.

**Actual costs:**
- Claude subscription: ~$20/mo
- Domain: ~$12/yr
- That's it

**Optional Patreon:** If people want to support, great. Supporters get:
- Community calls (fortnightly/monthly)
- Roadmap input
- Good vibes

**No features are gated. Ever.**

### 11.4 What You Get (Everything, Free)

| Feature | Included |
|---------|----------|
| Core editor | Full |
| Master/Project TM (dual system) | Full, unlimited |
| All file formats | 30+ |
| TM size | Unlimited |
| Projects | Unlimited |
| MT integration | All engines (bring your API keys) |
| QA checks | Full |
| Real-time collaboration | Full |
| Device sync | Unlimited devices |
| Self-hosting | Docker, easy setup |
| API & CLI | Full access |
| Source code | Open (AGPLv3) |
| Updates | Forever |

**The only costs you might have:**
- Your own MT API keys (DeepL, OpenAI, etc.) - pay the provider directly
- Your own server if self-hosting sync (or just use local/P2P)
- Your time to learn the tool

### 11.4 Goals

| Milestone | Target |
|-----------|--------|
| MVP | Working tool that can translate a real Trados package |
| v1.0 | Something people actually use |
| Long-term | Be the tool translators recommend to each other |

That's it. No growth hacking, no KPIs, no quarterly targets.

---

## 12. Risks & Mitigations

### 12.1 Technical Risks

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| TM performance at scale | Medium | High | SQLite optimization, indexing, caching |
| File format edge cases | High | Medium | Comprehensive test suite, user reports |
| Cross-platform issues | Medium | Medium | Tauri handles most, thorough testing |
| Sync conflicts | Medium | High | CRDT-based (Yjs), tested patterns |

### 12.2 Market Risks

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Limited awareness | High | High | Community building, ProZ presence |
| Translator conservatism | Medium | Medium | Migration tools, familiar shortcuts |
| Enterprise dismissal | Low | Low | Not our target market |
| OmegaT loyalty | Medium | Medium | UX differentiation, migration path |

### 12.3 Sustainability Risks

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Maintainer burnout | Medium | High | Build contributor community early |
| Lack of contributors | Medium | Medium | Good documentation, welcoming community |
| Funding for infrastructure | Low | Medium | Minimal infra needs (mostly local), donations |
| Competition from funded tools | Medium | Low | Different values, community loyalty |

---

## 13. Roadmap

### Phase 1: MVP (Months 1-3)

**Goal:** Usable tool for real translation work

| Month | Focus | Deliverables |
|-------|-------|--------------|
| 1 | Core infrastructure | TM engine, basic editor, XLIFF support |
| 2 | File formats & QA | DOCX/HTML/JSON, spell check, tag verify |
| 3 | Package handling | SDLPPX/SDLRPX, TM quarantine, export control |

**Exit Criteria:**
- Can translate real Trados package
- Master TM protected from export
- Basic QA functional
- Windows/Mac/Linux builds

### Phase 2: v1.0 (Months 4-6)

**Goal:** Feature-complete for professional use

| Month | Focus | Deliverables |
|-------|-------|--------------|
| 4 | Additional formats | PPTX, MD, YAML, IDML basics |
| 5 | Collaboration | Real-time editing, E2E sync |
| 6 | Polish & launch | Performance, UX refinement, marketing |

**Exit Criteria:**
- Real-time collaboration working
- Device sync (E2E encrypted)
- 20+ file formats
- Public launch

### Phase 3: Growth (Months 7-12)

**Goal:** Expand features, grow community

| Quarter | Focus | Key Features |
|---------|-------|--------------|
| Q3 | AI & advanced TM | AI assistant, fragment matching, big data TM |
| Q4 | Ecosystem | API, CLI, integrations, visual context |

### Long-term Vision

```
Year 1: Establish as translator-sovereignty alternative
Year 2: Become default for privacy-conscious translators
Year 3: Sustainable open-source project with commercial tiers
```

---

## 14. Appendix: Research Summary

### 14.1 Tools Analyzed

| Tool | Category | Key Insight |
|------|----------|-------------|
| SDL Trados | Desktop Enterprise | Industry standard but expensive, LSP-favoring |
| memoQ | Desktop Enterprise | Best TM (ContexTM), real-time collab |
| Phrase TMS | Cloud Enterprise | Best automation (Orchestrator), 31 MT engines |
| Wordfast | Desktop Affordable | Cross-platform, affordable |
| OmegaT | Free/Open Source | Free but dated UX |
| MateCat | Free Cloud | Modern MT but cloud-dependent |
| Smartcat | Cloud Freemium | AI-first but LSP marketplace |
| CafeTran | Desktop Affordable | Power features (Total Recall) |
| XTM Cloud | Cloud Enterprise | Visual context, on-prem option |
| Lokalise | Dev Platform | GitHub-native, OTA updates |
| Crowdin | Dev Platform | Crowdsourcing, AI pipeline |
| Transifex | Dev Platform | Native SDK (no file exchange) |

### 14.2 Key User Pain Points

1. **High costs** - Enterprise tools priced for LSPs
2. **TM extraction** - Packages require returning TM
3. **Cloud dependency** - No offline work
4. **Dated UX** - Legacy interfaces
5. **Learning curve** - Complex for new users
6. **Privacy concerns** - TMs on company servers

### 14.3 Feature Benchmark

| Feature | Best Implementation | Our Target |
|---------|---------------------|------------|
| TM Matching | memoQ ContexTM | 101%/102% context |
| Terminology | memoQ Qterm | Integrated, inflection-aware |
| File Formats | Trados (100+) | 30+ (focused) |
| MT Integration | Phrase (31 engines) | 5 engines |
| QA | memoQ (100+ checks) | 20+ checks |
| Collaboration | memoQ real-time | Real-time, E2E encrypted |
| AI | Smartcat AI Agents | AI assistant |
| Pricing | MateCat (free) | 100% free, forever |

---

## Document History

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 1.0 | 2026-01-07 | Human + Claude | Initial PRD |

---

## A Note on Development

This project is explicitly AI-assisted. The code, documentation, and architecture are developed collaboratively between humans and AI (primarily Claude). We're not hiding this - it's part of what makes the project possible without traditional funding or a large team.

The humans provide:
- Direction and vision
- Domain expertise (translation industry knowledge)
- Final decisions
- Testing with real workflows

The AI provides:
- Code generation
- Documentation
- Research synthesis
- Implementation details

This is noted for transparency, not as a disclaimer. We believe this model can produce quality software while keeping costs near zero.

---

*This document is a living specification. It will evolve as we build.*
