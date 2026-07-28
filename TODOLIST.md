# HouseCat - Development Todo List

> Historical planning document. Several items below predate the 0.1.0
> implementation and may no longer reflect the code. Use `CHANGELOG.md`, the
> test suite, and the current source tree as the authoritative status until
> this backlog is fully reconciled.

## Overview

This document tracks the development progress of HouseCat, a Computer-Assisted Translation (CAT) tool for independent localizers. Tasks are organized by phase and priority.

**Legend:**
- [ ] Not started
- [x] Completed
- [~] In progress / Partial

---

## Phase 1: MVP (Core Translation Workflow)

### 1.1 Translation Memory Engine

#### Core TM Functionality
- [x] Basic TM data model (`TranslationUnit` struct)
- [x] SQLite TM storage with FTS5 full-text search
- [x] Hash-based exact match lookup
- [x] Basic fuzzy matching algorithm (Levenshtein-based)
- [ ] Improved fuzzy matching with word-order scoring
- [ ] Dice coefficient integration for better accuracy
- [ ] Fragment matching (sub-segment leverage)
- [x] Concordance search via FTS5
- [ ] TM penalty system (older entries, client TM)

#### Context Matching (101%/102%)
- [x] Context matching data structures
- [x] 101% match implementation (preceding segment context)
- [x] 102% match implementation (preceding + following context)
- [x] Context hash storage and indexing
- [x] Context-aware TM lookup queries

#### Dual TM System
- [x] Master TM concept in data model
- [x] Project TM isolation
- [ ] Client TM quarantine (clearly marked, isolated)
- [x] TM source transparency in match results (show origin with icons)
- [ ] Selective merge from Project TM to Master TM
- [ ] TM merge conflict detection
- [ ] TM entry provenance tracking (project name, date, client)
- [ ] Master TM read-only enforcement in projects

#### TM Folder Structure (OmegaT-style)
- [ ] tm/ folder for reference TMs
- [ ] tm/auto/ - auto-populate exact matches (reliable, no prefix)
- [ ] tm/enforce/ - overwrite existing translations (highest priority)
- [ ] tm/mt/ - machine translation TMs (red background indicator)
- [ ] tm/penalty-xxx/ - apply penalty (0-100) to matches from folder
- [ ] tm/tmx2source/ - third language reference under source
- [ ] Penalty calculation: match% - penalty = adjusted score
- [ ] Visual indicators for TM source folder in match panel
- [ ] TM priority ordering based on folder location

#### TM Operations
- [x] TMX import parser
- [x] TMX export
- [x] Large TM import progress indicator
- [ ] Background TM indexing with progress
- [ ] TM maintenance (deduplication)
- [ ] TM cleanup (remove obsolete entries)
- [ ] TM merge tool (combine multiple TMs)
- [ ] TM statistics and analytics
- [ ] TM backup/restore
- [ ] TM entry editing (source/target modification)

#### Auto-Propagation
- [x] Identify identical segments in project
- [x] Propagate translations to identical segments
- [x] Propagation confirmation dialog
- [ ] Batch propagation for entire project
- [x] Propagation undo support
- [x] Batch propagation for entire project
- [ ] Auto-propagation toggle in project properties
- [ ] Save auto-populated status (remember which segments came from auto-populate)
- [ ] Highlight auto-populated segments differently
- [ ] Navigate to next/previous auto-populated segment

### 1.2 File Format Support

#### Implemented Parsers
- [x] XLIFF 1.2 parser (basic)
- [ ] XLIFF 1.2 parser (complete with all inline tags: g, x, bx, ex, ph, bpt, ept)
- [ ] XLIFF 2.0 parser
- [x] TMX 1.4b parser
- [x] TBX parser (terminology)
- [x] DOCX parser (basic paragraph extraction)
- [ ] DOCX parser (preserve formatting runs, styles)
- [ ] DOCX parser (tables support)
- [ ] DOCX parser (headers/footers)
- [ ] DOCX parser (text boxes)
- [x] JSON i18n parser
- [ ] JSON nested keys support
- [ ] JSON ICU MessageFormat support
- [x] SRT subtitle parser
- [x] Android XML parser (strings.xml)
- [ ] Android XML plurals quantity handling

#### Pending Parsers (MVP Priority)
- [ ] HTML parser (preserve structure, extract text nodes)
- [ ] Plain text parser with SRX segmentation rules
- [ ] XLSX (Excel) parser
- [ ] PO/POT (Gettext) parser with plural forms
- [ ] SDLXLIFF (Trados) parser
- [ ] CSV parser with configurable columns

#### Pending Parsers (Post-MVP)
- [ ] PPTX parser
- [ ] MQXLIFF (memoQ) parser
- [ ] Markdown parser (preserve formatting)
- [ ] YAML parser
- [ ] RESX (.NET) parser
- [ ] Properties (Java) parser
- [ ] VTT subtitle parser
- [ ] IDML (InDesign) parser
- [ ] iOS .strings parser
- [ ] iOS Stringsdict parser (plurals)
- [ ] ARB (Flutter) parser
- [ ] PHP arrays parser
- [ ] Ruby YAML parser
- [ ] XML with configurable XPath rules

#### Segmentation
- [ ] Sentence-based segmentation (SRX rules) - OmegaT feature
- [ ] Paragraph-based segmentation option
- [ ] Custom segmentation rules per language pair
- [ ] Segmentation preview before import
- [ ] SRX file import/export - OmegaT feature

#### File Filter Customization (OmegaT Features)
- [ ] Per-format filter options UI
- [ ] Source/target encoding override per format
- [ ] Filename pattern matching (include/exclude with wildcards)
- [ ] Custom file extension mapping
- [ ] Output filename template variables:
  - [ ] ${filename} - complete filename with extension
  - [ ] ${nameOnly} - filename without extension
  - [ ] ${extension} - file extension
  - [ ] ${targetLocale} - language+region (xx_YY)
  - [ ] ${targetLanguage} - language code (xx)
  - [ ] ${targetCountryCode} - region code (YY)
  - [ ] ${timestamp-????} - creation timestamp
- [ ] Bilingual file handling options (for formats like PO)
- [ ] Local vs global filter settings
- [ ] Enable/disable specific filters
- [ ] Hide leading/trailing tags option
- [ ] Remove leading/trailing whitespace option
- [ ] Preserve spaces for all tags option

#### Format-Specific Options (OmegaT Features)
- [ ] DOCX: translatable elements selection (comments, footnotes, etc.)
- [ ] DOCX: aggregate tags option
- [ ] DOCX: new paragraph on soft-returns
- [ ] HTML: translatable attributes selection
- [ ] HTML: paragraph break on <br>
- [ ] HTML: compress whitespace option
- [ ] HTML: remove comments option
- [ ] HTML: ignored content regex
- [ ] PO: standard vs monolingual mode
- [ ] PO: allow blank target segments
- [ ] PO: auto replace plural specification
- [ ] Java Properties: MessageFormat pattern checking
- [ ] Java Properties: Unicode literals handling
- [ ] XLIFF: compatibility mode for older versions
- [ ] XLIFF: target segment state handling

#### Package Handling
- [ ] SDLPPX import (Trados packages)
- [ ] SDLRPX export (return packages)
- [ ] TM quarantine from packages
- [ ] MQXLZ import (memoQ packages)
- [ ] Package content preview before import
- [ ] Selective file import from packages
- [ ] Return package TM inclusion toggle (default OFF for Master TM protection)

### 1.3 Editor Interface

#### Segment Grid
- [x] Basic segment grid component
- [x] Source/target column layout
- [x] Segment status indicators
- [x] Virtual scrolling for large files (1000+ segments) using react-window
- [x] Segment filtering by status (untranslated, draft, translated, reviewed, locked)
- [x] Segment filtering by QA warnings
- [x] Segment filtering by match type (100%, fuzzy, MT, no match)
- [x] Segment search (source/target text, regex support)
- [x] Segment locking UI
- [x] Batch segment operations (confirm all, clear all targets)
- [x] Segment context preview (show surrounding segments in SourcePanel)
- [x] Segment index/ID display
- [x] Jump to segment by number
- [x] Segment bookmarking
- [ ] Drag and drop files onto editor - OmegaT feature

#### Display Options (OmegaT Features)
- [x] Show/hide non-breaking spaces (visible marker)
- [x] Show/hide whitespace characters
- [x] Show/hide paragraph delimitation markers
- [x] Show/hide Bidi control characters (LRM, RLM, etc.)
- [x] Mark translated segments (yellow background)
- [x] Mark untranslated segments (violet background)
- [ ] Mark auto-populated segments (different background)
- [x] Mark repeated segments (gray background)
- [x] Mark segments with notes (cyan background)
- [x] Mark glossary matches (underline in source)
- [ ] Mark LanguageTool issues (underline)
- [ ] Display source segments: all vs current only
- [ ] Display modification info (time/author above segment)
- [ ] Aggressive font fallback for CJK characters
- [x] Configurable source/target font size
- [x] Configurable source/target font family
- [ ] Restore default window layout

#### Source Panel
- [x] SourcePanel component (dedicated source display)
- [x] Source text with inline tag visualization
- [x] Term highlighting from glossary
- [x] Copy source button
- [x] Source character/word count (CJK-aware)

#### Target Editor
- [x] Basic text input
- [x] Auto-save with debouncing
- [x] TargetCell component with proper focus management
- [x] Inline tag visualization (colored placeholders via TagRenderer)
- [x] Tag insertion via keyboard (F8 or dedicated key)
- [ ] Tag deletion with confirmation
- [ ] Tag reordering via drag-and-drop
- [x] Tag validation (matching source tags - missing tag count shown)
- [x] Missing tag warnings (inline - shown in header)
- [x] Undo/redo support (Ctrl+Z/Ctrl+Y) - segment-level only

#### Edit Operations (OmegaT Features)
- [x] Replace with match or selection (Ctrl+R)
- [x] Insert match or selection at cursor (Ctrl+I)
- [x] Replace entire target with source (Ctrl+Shift+R)
- [x] Insert source at cursor (Ctrl+Shift+I)
- [x] Select source text (Ctrl+Shift+A)
- [x] Replace with machine translation (Ctrl+M)
- [x] Create glossary entry from selection (Ctrl+Shift+G)
- [x] Remove translation (Ctrl+Shift+X) - delete target
- [ ] Use as default translation (for multiple translations)
- [ ] Create alternative translation
- [ ] Find and replace (project-wide, Ctrl+H)

#### Search & Replace (OmegaT Features)
- [x] Search dialog with options (Ctrl+F)
- [x] Replace dialog (Ctrl+K or Ctrl+H)
- [x] Literal/exact text search
- [x] Regular expression search (Java regex)
- [x] Case-sensitive toggle
- [x] Whole word matching toggle
- [x] Search scope: source text only
- [x] Search scope: target text only
- [ ] Search scope: notes/comments
- [ ] Search scope: current file vs all files
- [ ] Search in TM (concordance)
- [ ] Search in glossaries
- [x] Search results pane with navigation
- [x] Click result to jump to segment
- [ ] Filter editor to show only matches
- [ ] Replace next occurrence
- [x] Replace all occurrences
- [x] Replace preview before applying
- [ ] Search history dropdown
- [x] Repeat last search (F3)
- [ ] External search integration (web lookup)
- [x] Copy source to target (Ctrl+Shift+C)
- [x] Clear target (Ctrl+Delete)
- [x] Target character/word count (CJK-aware)
- [x] Max length indicator (when defined)
- [ ] Auto-complete from TM/glossary

#### Auto-Completion (OmegaT Features)
- [x] Auto-completer popup on typing
- [x] Glossary entries auto-completion
- [ ] Auto-text entries (frequently used phrases)
- [ ] Character table (special characters)
- [x] History entries (previously used translations)
- [x] TM matches auto-completion
- [ ] Configurable auto-completion sources
- [x] Keyboard shortcut to trigger (Ctrl+Space)

#### Text Shortcuts (CafeTran Feature)
- [ ] Shorthand expansion (abbreviation → full text)
- [ ] Assign abbreviations to frequently-used strings
- [ ] Auto-suggest based on first letters of multi-word terms
- [ ] Save shortcuts to persistent file
- [ ] Include formatting/tags in expansions
- [ ] Quick access to chemical formulas, legal terms, etc.

#### Predictive Typing (memoQ Muse-like)
- [ ] Statistical predictions based on TM content
- [ ] Predict next few words (not full sentences like MT)
- [ ] Learn from translation patterns
- [ ] Suggest based on source text + already typed text
- [ ] Trainable on project-specific content

#### Matchboard (CafeTran Feature)
- [ ] Central display of all matches (TM, glossary, fragments, auto-assembled)
- [ ] Matches arranged alphabetically for browsing
- [ ] One-click insertion into target segment
- [ ] Unified view across all resources
- [ ] Split segment
- [ ] Merge segments
- [ ] Overwrite mode toggle (INS/OVR) - OmegaT feature
- [ ] Cursor lock toggle (LCK/UNL) - lock cursor in segment - OmegaT feature
- [x] Case switching (lower/UPPER/Title/Sentence case, Shift+F3) - OmegaT feature
- [ ] Register identical translation (mark translation = source intentionally) - OmegaT feature
- [ ] Set empty translation (mark as intentionally untranslated) - OmegaT feature
- [ ] Export selection to file - OmegaT feature
- [ ] Insert Bidi control characters (LRM, RLM, LRE, RLE, PDF) - OmegaT feature

#### Tag Renderer
- [x] TagRenderer component for inline tags
- [x] Visual tag representation (colored badges)
- [x] Tag ID display on hover
- [x] Opening/closing tag pairing visualization
- [x] Standalone tag styling
- [x] Placeholder tag styling
- [x] Tag click to select/copy

#### Status Indicator
- [x] StatusIndicator component
- [x] Color-coded status dots/icons
- [x] Status tooltip on hover
- [x] Click to change status
- [x] Match percentage display
- [x] MT indicator icon
- [x] QA warning indicator
- [x] Lock indicator

#### Keyboard Shortcuts
- [x] Basic keyboard navigation
- [x] Confirm segment (Ctrl+Enter)
- [x] Navigate next/previous (Ctrl+Down/Up)
- [x] Navigate next untranslated (Ctrl+Shift+Down or Ctrl+U)
- [x] Navigate next translated (Ctrl+Shift+U) - OmegaT feature
- [x] Navigate to segment by number (Ctrl+J) - OmegaT feature
- [x] Navigate to next/previous note (Ctrl+Alt+N/P) - OmegaT feature
- [x] Navigate to next unique segment (Ctrl+Shift+K) - OmegaT feature
- [x] History back/forward (Ctrl+Shift+P/N) - OmegaT feature
- [x] Go to source of selected match (Ctrl+Shift+M) - OmegaT feature
- [x] Insert TM match (Ctrl+1/2/3/4/5)
- [x] Replace with TM match (Ctrl+R) - OmegaT feature
- [x] Insert MT suggestion (Ctrl+Shift+M or Ctrl+M)
- [x] Copy source (Ctrl+Shift+C)
- [x] Replace with source (Ctrl+Shift+R) - OmegaT feature
- [x] Select source text (Ctrl+Shift+A) - OmegaT feature
- [x] Insert missing tags (Ctrl+Shift+T) - OmegaT feature
- [x] Insert next missing tag (Ctrl+T or F8)
- [x] Open concordance search (Ctrl+F3 or F3)
- [x] Add term to glossary (Ctrl+Shift+G) - OmegaT feature
- [ ] Search dictionaries (Alt+Shift+D) - OmegaT feature
- [x] Toggle QA panel (F7)
- [x] Toggle TM panel (F1)
- [x] Toggle QA panel (F2)
- [x] Toggle Glossary panel (F3)
- [x] Toggle MT panel (F4)
- [x] Toggle Notes panel (F5)
- [x] Focus source/target (Tab)
- [ ] Focus notepad (Ctrl+Alt+N) - OmegaT feature
- [x] Focus editor (Ctrl+Alt+E) - OmegaT feature
- [ ] Trados-compatible shortcut profile
- [ ] memoQ-compatible shortcut profile
- [ ] OmegaT-compatible shortcut profile
- [ ] Customizable shortcuts with conflict detection
- [x] Shortcut cheat sheet modal (Shift+?)

#### Panels (Right Sidebar)
- [x] TM matches panel (basic)
- [x] TM matches panel - match source indication (Master/Project/Client with icons)
- [x] TM matches panel - context match highlighting (101%/102% badge)
- [x] TM matches panel - fuzzy diff highlighting
- [x] TM matches panel - one-click insert
- [ ] TM matches panel - origin info (project, date)
- [ ] TM matches panel - three percentages display (stemming, no-stemming, full text)
- [x] TM matches panel - keyboard select match (Ctrl+1-5)
- [x] TM matches panel - match penalty display (from penalty folders)
- [ ] TM matches panel - MT indicator (red background for tm/mt/ matches)
- [x] Glossary panel (basic)
- [x] Glossary panel - term highlighting in source segment
- [x] Glossary panel - definition on hover
- [ ] Glossary panel - forbidden term warning
- [x] Glossary panel - quick add term button
- [x] MT suggestions panel
- [x] MT panel - provider indicator
- [x] MT panel - confidence score (if available)
- [x] MT panel - retry button
- [x] QA warnings panel (basic)
- [x] QA panel - severity icons (error/warning/info)
- [x] QA panel - click to jump to issue
- [x] QA panel - ignore warning option
- [ ] QA panel - auto-fix button (where applicable)
- [x] Notes/comments panel
- [x] Notes panel - add comment
- [x] Notes panel - comment history
- [ ] Concordance search panel
- [ ] Reference panel (future - style references)
- [ ] Voice profile panel (future)

#### Dictionaries Panel (OmegaT Feature)
- [ ] Bilingual dictionary support (separate from glossaries)
- [ ] StarDict format support
- [ ] Dictionary folder configuration
- [ ] Auto-lookup on segment entry
- [ ] Manual dictionary search
- [ ] Multiple dictionaries per project

#### Segment Notes Panel (OmegaT Feature)
- [ ] Editable notes per segment (Notepad pane)
- [ ] Notes stored in project TM
- [ ] Navigate to next/previous segment with notes
- [ ] Notes search
- [ ] Notes export

#### Source Comments Panel (OmegaT Feature)
- [ ] Display comments from source files (PO, XLIFF, etc.)
- [ ] Non-editable display
- [ ] Comments stored in file format metadata

#### Segment Properties Panel (OmegaT Feature)
- [ ] Show segment metadata
- [ ] Repetition status (FIRST, repeated)
- [ ] Source file path
- [ ] Segment ID
- [ ] Custom properties from file format

#### Multiple Translations (OmegaT Feature)
- [ ] Alternative translations for same source segment
- [ ] Context-based differentiation
- [ ] Default translation selection
- [ ] Create alternative translation command
- [ ] Use as default translation command

#### Panel Management
- [x] Collapsible panels
- [ ] Panel reordering (drag-and-drop)
- [ ] Panel size adjustment
- [ ] Remember panel state
- [ ] Fullscreen panel mode
- [ ] Panel grouping with tabs (OmegaT feature)
- [ ] Panel notifications (highlight tab when content available)
- [ ] Dock/undock panels

### 1.4 Glossary/Terminology

#### Core Functionality
- [x] Term data model
- [x] TBX import/export
- [x] Basic term storage
- [ ] Term matching in source segments
- [ ] Quick term add from selection (Ctrl+Shift+G)
- [ ] Case-sensitive/insensitive matching option per term
- [ ] Forbidden terms (terms to avoid) with warning
- [ ] Multi-glossary support per project
- [ ] Glossary priority ordering
- [ ] Project writable glossary (glossary.txt)
- [ ] Read-only reference glossaries

#### Term Display (OmegaT Features)
- [ ] Source term highlighting in segment grid (underline)
- [ ] Term tooltip with target and definition
- [ ] Missing term translation warning
- [ ] Source term displayed before "=" sign
- [ ] Target terms after "=" sign
- [ ] Numbered comments displayed below terms
- [ ] Writable glossary terms in bold
- [ ] Glossary filename shown on hover
- [ ] Hyperlinks in comments (local files, web URLs)
- [ ] Right-click on term to insert into translation

#### Glossary Matching Options (OmegaT Features)
- [ ] Match term groups even if terms appear separately
- [ ] Use stemming for fuzzy matching
- [ ] Ignore matches with very different case
- [ ] Replace matches when inserting source text

#### Advanced Features
- [ ] Part of speech support
- [ ] Term inflection recognition
- [ ] Term synonyms
- [ ] Term images/context
- [ ] Auto-suggest terms from TM patterns
- [ ] Term extraction from TM
- [ ] Duplicate term detection

### 1.4.1 Dictionary Support (OmegaT Feature)

#### Dictionary Functionality
- [ ] Dictionary folder (dictionary/)
- [ ] StarDict format support (.dz, .idx, .ifo)
- [ ] Lingvo DSL format support
- [ ] Auto-lookup on segment entry
- [ ] Manual dictionary search (Alt+Shift+D)
- [ ] Dictionary pane in UI
- [ ] Multiple dictionaries per project
- [ ] Fuzzy matching option for dictionaries
- [ ] Condensed view option
- [ ] Ignore list (ignore.txt) for excluded words

### 1.5 Quality Assurance

#### Implemented Checks
- [x] QA engine framework
- [x] Empty target detection

#### Tag Validation (OmegaT Features)
- [x] Missing tags detection (source tag not in target)
- [x] Extra tags detection (target tag not in source)
- [x] Misplaced tags detection (wrong order)
- [ ] Malformed tags detection (unpaired)
- [ ] Paired tag validation (opening/closing match)
- [ ] Standalone tag validation
- [ ] Custom tag regex patterns
- [x] Printf variable checking (%s, %d, etc.)
- [x] Java MessageFormat placeholder checking ({0}, {1})
- [ ] Allow different tag order option
- [ ] Tag display in red for visibility

#### Content Checks
- [x] Number consistency check (with locale awareness)
- [x] Punctuation consistency check (end punctuation)
- [ ] Terminology compliance check (glossary terms)
- [x] Double space detection
- [x] Leading/trailing space check
- [x] Capitalization check (sentence start)
- [x] Bracket/quote consistency (paired characters)
- [x] Length check (character/word limits)
- [ ] Regex-based custom rules
- [x] Untranslated segment detection
- [x] Identical source/target warning (for non-identical content)
- [x] Inconsistency check (same source, different targets)
- [x] URL/email preservation check
- [x] Date format consistency
- [x] Measurement unit consistency
- [x] Currency consistency
- [ ] Trademark/brand name check
- [x] Double word detection

#### Spell Checking (OmegaT Features)
- [ ] Hunspell dictionary integration
- [ ] Dictionary installation UI
- [ ] Multiple dictionaries per project
- [ ] Language code matching (target lang → dictionary)
- [ ] Real-time spell checking (as-you-type)
- [ ] Spell issues in Check Issues dialog
- [ ] Dictionary management (install/remove)

#### Grammar Checking (OmegaT Features)
- [ ] LanguageTool integration
- [ ] Grammar issue detection
- [ ] Configurable grammar rules
- [ ] Grammar issues in Check Issues dialog
- [ ] Mark LanguageTool issues in editor (underline)

#### QA UI (OmegaT Features)
- [x] QA panel for current segment
- [ ] Check Issues dialog (Ctrl+Shift+V)
- [ ] Four issue categories: Tags, Spelling, Terminology, LanguageTool
- [ ] Sortable results table
- [ ] Double-click to navigate to segment
- [ ] Context menu: Correct / Ignore
- [ ] Batch QA run (entire file/project)
- [ ] Check Issues for current file only
- [ ] QA progress indicator
- [ ] QA report generation (HTML/PDF)
- [ ] QA profiles (per-client settings)
- [ ] Ignore specific warnings (per segment)
- [ ] Ignore warning patterns (project-wide)
- [ ] QA severity levels (error blocks confirm, warning doesn't)
- [ ] QA auto-fix where applicable

#### Export Validation (OmegaT Features)
- [ ] Block file creation with tag issues option
- [ ] Validate on export (show issues dialog)
- [ ] Check issues when leaving segment option
- [ ] Force resolution of blocking issues before export

#### Linguistic Quality Assessment - LQA (memoQ Feature)
- [ ] Human-structured feedback and error categorization
- [ ] Translation scoring and grading
- [ ] Structured reviewer comments
- [ ] Error type taxonomy (terminology, grammar, style, etc.)
- [ ] Quality score calculation

#### Auto-Translation Rules (memoQ Feature)
- [ ] Define source-target pairs for automatic translation
- [ ] Regex-based source patterns with replacements
- [ ] Priority control among auto-translation rules
- [ ] Auto-translate dates, measurements, boilerplate text

### 1.6 Machine Translation

#### Providers
- [x] MT provider trait/interface
- [x] DeepL integration
- [x] OpenAI integration
- [x] Ollama integration (local models)
- [ ] Google Translate integration
- [ ] Anthropic Claude integration
- [ ] Microsoft Translator integration
- [x] Custom MT endpoint support (OpenAI-compatible API)
- [ ] Provider fallback chain

#### MT Features
- [ ] Per-segment MT on demand
- [ ] Batch MT (pre-translate)
- [ ] MT provider configuration UI
- [ ] API key secure storage (encrypted in OS keychain)
- [ ] MT usage logging
- [ ] MT confidence scores display
- [ ] MT for selected text only
- [ ] MT language pair validation
- [ ] MT rate limiting (respect API limits)
- [ ] MT cache (don't re-translate identical segments)
- [ ] MT disable for sensitive content option

### 1.7 Project Management

#### Core Features
- [x] Project creation
- [x] Project opening/closing
- [x] Recent projects list
- [x] Project settings storage
- [ ] Project statistics (word count, progress, leverage)
- [ ] Project-level language pair enforcement
- [ ] Project templates
- [ ] Project duplication
- [ ] Project archiving
- [ ] Project deletion with confirmation
- [ ] Project reload (F5) - detect external changes
- [ ] Project save (Ctrl+S) - manual save trigger

#### Project Folder Structure (OmegaT-style)
- [ ] source/ folder for source files
- [ ] target/ folder for translated output
- [ ] tm/ folder for reference TMs (see TM Folder Structure)
- [ ] glossary/ folder for glossary files
- [ ] dictionary/ folder for dictionaries
- [ ] omegat/ folder for project system files:
  - [ ] project_save.tmx - main translation memory
  - [ ] project_save.tmx.bak - backup on every save
  - [ ] project_save.tmx.[timestamp].bak - timestamped backups (up to 10)
  - [ ] project_stats.txt - project statistics
  - [ ] segmentation.conf - local segmentation rules (optional)
  - [ ] filters.xml - local file filters (optional)
- [ ] omegat.project - project configuration file
- [ ] Quick access to project folders (Project > Access Project Contents)

#### Project Properties (OmegaT Features)
- [ ] Source and target language selection (BCP-47)
- [ ] Automatic tokenizer selection per language
- [ ] Sentence vs paragraph segmenting toggle
- [ ] Local vs global segmentation rules
- [ ] Auto-propagation of translations toggle
- [ ] Hide tags option
- [ ] Post-processing commands
- [ ] File location customization (any path on system)
- [ ] File/folder exclusion patterns

#### File Management
- [x] Import file modal (Jira-style UI)
- [x] Export file modal
- [x] File list in sidebar
- [ ] File tree view (for multi-file projects)
- [ ] Multi-file import (folder import)
- [ ] Add files via drag-and-drop
- [ ] Batch export (all files) - Ctrl+D
- [ ] Export current file only - Ctrl+Shift+D
- [ ] File progress tracking (translated/reviewed segments)
- [ ] File reordering
- [ ] File renaming
- [ ] File deletion with confirmation
- [ ] File status indicators in sidebar
- [ ] Folder hierarchy preserved in export

#### Auto-Save (OmegaT Features)
- [ ] Auto-save interval (default: 3 minutes, configurable)
- [ ] Timestamped backup on project load (up to 10)
- [ ] .bak file on every manual save

#### Analysis & Reporting
- [ ] Analysis report (leverage statistics)
- [ ] Word count by file
- [ ] Word count by status
- [ ] Fuzzy match breakdown (100%, 95-99%, 85-94%, etc.)
- [ ] No match count
- [ ] Repetition count (internal + cross-file)
- [ ] Analysis export (Excel/CSV)
- [ ] Progress over time chart
- [ ] Match statistics per file (OmegaT-style) - separate from word count
- [ ] Standard statistics vs match statistics distinction
- [ ] Statistics update on project reload

---

## Phase 2: Version 1.0 (Professional Features)

### 2.1 Integrated Version Control (GitKraken-style)

HouseCat uses embedded libgit2 for local version control, ensuring version control works offline and without external dependencies. For team workflows, users can integrate with external Git remotes or other VCS systems (see 2.2).

#### Core Git Operations (Embedded libgit2)
- [x] Git repository initialization (auto-init on project create)
- [x] Basic commit creation
- [x] Branch listing
- [ ] Branch creation with user-friendly names
- [ ] Branch switching with dirty check (warn uncommitted changes)
- [ ] Branch merging (fast-forward and three-way)
- [ ] Conflict detection
- [ ] Conflict resolution helpers (choose ours/theirs/both)
- [x] Commit history retrieval
- [ ] Diff generation (segment-level, not line-level)
- [ ] Rollback to checkpoint
- [ ] Cherry-pick specific changes
- [ ] Branch deletion with safety check

#### Auto-Versioning (Translator-Friendly Defaults)
- [ ] Auto-checkpoint on file save (configurable: every save, every N minutes, manual only)
- [ ] Auto-checkpoint on significant events (file import, export, TM apply)
- [ ] Checkpoint grouping (batch rapid saves into single checkpoint)
- [ ] Checkpoint naming convention (auto-generate meaningful names)
- [ ] Max checkpoint history limit (configurable, auto-prune old)
- [ ] Checkpoint size optimization (pack objects periodically)

#### Version Control UI
- [x] Basic Git view component
- [ ] Visual commit graph (D3.js/Dagre based)
- [ ] Branch list sidebar with current indicator
- [ ] One-click branch creation ("Try different approach" button)
- [ ] Side-by-side version comparison
- [ ] Segment-level diff view (highlighted changes in translation)
- [ ] Merge dialog with preview
- [ ] Conflict resolution UI (three-pane merge)
- [ ] Checkpoint comments/notes input
- [ ] Time travel (browse any point in history)
- [ ] Commit details panel (show changed segments)
- [ ] Branch rename
- [ ] Quick compare: current vs last checkpoint
- [ ] Quick compare: current vs any checkpoint (dropdown)

#### Segment-Level Diffing
- [ ] Identify changed segments between versions
- [ ] Highlight added/removed/modified text within segments
- [ ] Show segment status changes (draft → translated)
- [ ] Filter diff view to only show changed segments
- [ ] Word-level diff within segment text
- [ ] Export diff report (for client review)

#### User-Friendly Terminology
- [ ] "Version" instead of "Branch" throughout UI
- [ ] "Checkpoint" instead of "Commit"
- [ ] "Compare" instead of "Diff"
- [ ] "Accept Changes" instead of "Merge"
- [ ] "Rollback" instead of "Revert"
- [ ] Inline tooltips explaining each action
- [ ] Onboarding tour for version control
- [ ] "Save Point" as alternative term for Checkpoint

#### Version History Search
- [ ] Search checkpoints by message
- [ ] Search checkpoints by date range
- [ ] Search for checkpoints containing specific segment changes
- [ ] Filter by branch/version

### 2.2 Third-Party VCS Integration

#### VCS Provider Framework
- [ ] VCS provider trait/interface (abstract over git, svn, etc.)
- [ ] Provider detection from project directory
- [ ] Provider selection in project settings
- [ ] Unified VCS status display regardless of provider

#### Git (External) Integration
- [ ] Detect existing .git repository
- [ ] Use system git binary when available
- [ ] Fall back to embedded libgit2 when system git unavailable
- [ ] SSH key authentication (use system SSH agent)
- [ ] HTTPS credential helper integration
- [ ] GPG signing support (use system gpg)
- [ ] Git hooks support (pre-commit, post-commit)
- [ ] .gitignore handling (auto-exclude .housecat cache files)
- [ ] Submodule awareness (don't break submodules)

#### GitHub/GitLab/Bitbucket Integration
- [ ] Remote repository detection
- [ ] OAuth authentication flow
- [ ] Personal access token support
- [ ] Clone remote repository
- [ ] Push/pull with progress indicator
- [ ] Fetch with background refresh
- [ ] Stash support (stash before switch, apply after)
- [ ] Remote branch tracking
- [ ] Upstream/downstream indicators

#### SVN Integration (Future)
- [ ] SVN working copy detection
- [ ] Basic checkout/update/commit
- [ ] Status display
- [ ] Log viewing

#### Perforce Integration (Future)
- [ ] P4 workspace detection
- [ ] Basic sync/submit
- [ ] Changelist support

### 2.3 Additional File Formats (v1.0)

- [ ] PPTX parser (slides, notes)
- [ ] Markdown parser (preserve formatting codes)
- [ ] YAML parser (i18n format)
- [ ] IDML (InDesign) basics

### 2.4 Advanced TM Features

#### Fragment Assembly (memoQ/CafeTran Feature)
- [ ] Sub-segment matching from TM
- [ ] Sub-segment matching from term bases
- [ ] Combine multiple fragment matches into patchwork suggestion
- [ ] Coverage threshold configuration (e.g., >50% of source)
- [ ] Delete untranslated source text option
- [ ] Fragment match indicator in results
- [ ] Add fragment to memory (select source + target, save as fragment)
- [ ] Fragments memory separate from full-segment TM

#### Segment Patterns (CafeTran Feature)
- [ ] Pattern templates with placeholders ({1}, {2}, etc.)
- [ ] Auto-fill placeholders from glossaries/fragments
- [ ] Pattern-based auto-assembling for repetitive structures

#### Context-Aware Terminology (CafeTran C-3A Feature)
- [ ] 3-dimensional glossary: source + target + context trigger
- [ ] Context field for disambiguating polysemous terms
- [ ] Regex support for context determiners
- [ ] Auto-select correct translation based on surrounding context

#### MT + Terminology Integration (CafeTran Feature)
- [ ] Replace MT terms with preferred terminology from TM/glossary
- [ ] "Improve Auto-assembling with MT" option
- [ ] Combine MT speed with personal terminology preferences
- [ ] TM maintenance tools (deduplicate, clean, merge)
- [ ] Big data TM optimization (SQLite indexing for 500K+ TUs)
- [ ] In-memory TM index for hot lookups
- [ ] TM statistics and analytics dashboard
- [ ] Auto-learning (suggest terms from TM patterns)
#### Text Alignment Tool (OmegaT Feature)
Create TM from source + existing translation pairs:
- [ ] Alignment wizard UI (Tools > Align Files)
- [ ] Select source and target files to align
- [ ] Auto-alignment algorithm (Viterbi, Forward-Backward)
- [ ] Comparison modes: Heapwise (global), Parsewise (segment-by-segment), ID (key=value)
- [ ] Statistical distributions: Normal, Poisson
- [ ] Counter selection: Character (CJK) vs Word (Western)
- [ ] Manual adjustment operations:
  - [ ] Move segment up/down
  - [ ] Split segment at cursor
  - [ ] Merge consecutive segments
  - [ ] Edit segment text
- [ ] Mark accepted (green) / needs review (red)
- [ ] Pinpoint align for distant segments
- [ ] Realign pending after manual corrections
- [ ] Keep checkbox per row (only checked rows exported)
- [ ] Average score display (lower = better alignment)
- [ ] Remove tags option
- [ ] Highlight pattern (regex, default: numbers)
- [ ] Export to TMX
- [ ] Sentence vs paragraph segmentation mode
- [ ] TM entry modification tracking (who/when changed)

#### LiveDocs (memoQ Feature)
- [ ] Use bilingual documents directly as TM (no conversion)
- [ ] ActiveTM: Query bilingual docs without TM import
- [ ] LiveAlign: Align on-the-fly during translation
- [ ] Library: Monolingual reference documents for concordance
- [ ] Reference file attachments (PDFs, images) in project

#### Segment Modification Tracking (OmegaT Feature)
- [ ] Track segment creation user (initialCreationID)
- [ ] Track segment creation date (initialCreationDate)
- [ ] Track last modification user (changeID)
- [ ] Track last modification date (changeDate)
- [ ] Display modification info above segment in editor
- [ ] User name configuration in preferences
- [ ] Store modification metadata in project TM

### 2.5 Workflow Features

- [ ] Project templates (save/reuse configurations)
- [ ] Batch processing (multiple files)
- [ ] Pre-translation (apply TM/MT before editing)
- [ ] Pre-translation threshold settings
- [ ] Analysis reports (word counts, leverage)
- [ ] Export reports (PDF/Excel statistics)
- [ ] Deadline tracking
- [ ] Project notes

### 2.6 Sync & Backup

- [ ] Device sync (E2E encrypted)
- [ ] Key management UI (generate, backup, restore)
- [ ] Self-host option (Docker deployment)
- [ ] Local automated backups (configurable frequency)
- [ ] Backup restoration wizard
- [ ] TM entry history tracking
- [ ] Conflict resolution for sync

---

## Phase 3: Version 2.0 (Advanced Features)

### 3.1 AI Features

#### Core AI Integration
- [ ] AI assistant for context explanations
- [ ] AI-powered terminology extraction from TM
- [ ] Style suggestions based on corpus
- [ ] Quality estimation (confidence scores)
- [ ] Post-editing suggestions for MT output
- [ ] AI-powered QA (catch semantic issues)

#### Voice Profiles & Tone Assessment
- [x] Voice profile data model
- [ ] Voice profile editor UI
- [ ] Voice trait editor (add/remove traits)
- [ ] Reference line examples editor
- [ ] Segment tagging with voices
- [ ] AI-powered tone check on confirm
- [ ] Tone score display (1-5 scale)
- [ ] Batch tone review
- [ ] Suggestion accept/reject workflow
- [ ] Profile refinement from good examples
- [ ] Voice profile import/export

#### Style References
- [ ] Style reference data model and storage
- [ ] Segment linking to references
- [ ] Cross-project search for similar segments
- [ ] Reference panel in editor
- [ ] External document linking (PDFs, images)
- [ ] Reference inheritance from templates
- [ ] Reference tagging system

### 3.2 Extensibility & Scripting (OmegaT Features)

#### Scripting System
- [ ] Scripts folder in configuration directory
- [ ] Scripting window (Tools > Scripting)
- [ ] Script slots (1-12) for quick execution
- [ ] Keyboard shortcuts for script slots
- [ ] Script access to current segment (source/target)
- [ ] Script access to project paths
- [ ] Script access to language codes
- [ ] Built-in utility scripts
- [ ] Community script repository integration

#### Plugin Architecture
- [ ] Plugin manifest format
- [ ] Plugin categories:
  - [ ] File filters (parsers)
  - [ ] Tokenizers (language-specific)
  - [ ] Machine translation connectors
  - [ ] Glossary handlers
  - [ ] Dictionary drivers
  - [ ] UI themes
  - [ ] QA rules
- [ ] Plugin installation via GUI
- [ ] Plugin enable/disable
- [ ] Plugin version compatibility check
- [ ] Plugin folder location

### 3.3 Developer Integrations

- [ ] CLI tool for automation
- [ ] REST API for external integrations
- [ ] GitHub/GitLab integration (sync with repos)
- [ ] CI/CD pipeline integration
- [ ] Webhooks for event notifications
- [ ] SDK for custom integrations

### 3.3 Advanced QA

- [ ] LQA framework (quality scoring: MQM, LISA)
- [ ] Custom scripted QA rules (JavaScript)
- [ ] QA profiles per client
- [ ] AI-powered quality assessment
- [ ] QA trend tracking over time

### 3.4 Visual Context

- [ ] In-context preview (see layout while translating)
- [ ] Screenshot mapping to segments
- [ ] WYSIWYG mode for supported formats
- [ ] Mobile preview (for app localization)
- [ ] Web preview (for HTML/web content)

### 3.5 Personal MT Models

- [ ] TM export in fine-tuning formats (JSONL, Parquet)
- [ ] Fine-tuning recipes for Gemma/Llama/Mistral
- [ ] LoRA/QLoRA support for efficient training
- [ ] Custom model integration as MT provider
- [ ] Ollama hosting for personal models
- [ ] Model performance comparison

### 3.6 Going Direct (LSP Disintermediation)

- [ ] Word count and analysis for client quotes
- [ ] Quote generation with pricing tiers
- [ ] Simple invoicing from projects
- [ ] Client profiles (preferences, TMs, rates)
- [ ] Client TM segregation
- [ ] Professional delivery packaging
- [ ] Delivery scheduling (manage client perception)
- [ ] Project history per client

---

## UI/UX Design System

### Design Philosophy
- [ ] Establish Jira/Atlassian design language as base
- [ ] Google Blue (#4285F4) as primary brand color
- [ ] Clean, professional aesthetic suitable for productivity tool
- [ ] Reduce visual noise - focus on content
- [ ] Consistent interaction patterns throughout

### Design Tokens & Theming

#### Color System
- [ ] Define primary color palette (Google Blue based)
- [ ] Define secondary/accent colors
- [ ] Define semantic colors (success, warning, error, info)
- [ ] Define neutral/gray scale (backgrounds, borders, text)
- [ ] Dark mode color palette
- [ ] High contrast mode for accessibility
- [ ] Color CSS variables in Tailwind config

#### Typography
- [ ] Define font stack (Inter or system fonts)
- [ ] Define type scale (xs, sm, base, lg, xl, 2xl, 3xl)
- [ ] Define font weights (normal, medium, semibold, bold)
- [ ] Define line heights
- [ ] Monospace font for code/segments
- [ ] Japanese/CJK font fallbacks

#### Spacing & Layout
- [ ] Define spacing scale (0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64)
- [ ] Define border radius scale
- [ ] Define shadow scale (sm, md, lg, xl)
- [ ] Define z-index scale
- [ ] Grid system for layouts
- [ ] Breakpoints for responsive design

#### Animation & Motion
- [ ] Define transition durations (fast, normal, slow)
- [ ] Define easing curves
- [ ] Loading spinner animation
- [ ] Skeleton loading states
- [ ] Micro-interactions (button hover, focus rings)
- [ ] Panel collapse/expand animations
- [ ] Toast notification animations

### Common UI Components

#### Buttons
- [ ] Button component with variants (primary, secondary, ghost, danger)
- [ ] Button sizes (sm, md, lg)
- [ ] Button with icon
- [ ] Icon-only button
- [ ] Button loading state
- [ ] Button disabled state
- [ ] Button group

#### Form Elements
- [ ] Input component
- [ ] Textarea component
- [ ] Select/Dropdown component
- [ ] Checkbox component
- [ ] Radio component
- [ ] Switch/Toggle component
- [ ] Slider component
- [ ] File input component
- [ ] Form validation states
- [ ] Form error messages
- [ ] Form labels and help text

#### Overlays & Dialogs
- [ ] Modal/Dialog component (Jira-style)
- [ ] Modal sizes (sm, md, lg, xl, fullscreen)
- [ ] Modal with form
- [ ] Confirmation dialog
- [ ] Alert dialog
- [ ] Drawer/Slide-over component
- [ ] Popover component
- [ ] Tooltip component
- [ ] Context menu (right-click)

#### Feedback
- [ ] Toast/Notification component
- [ ] Toast variants (success, error, warning, info)
- [ ] Toast with action button
- [ ] Progress bar component
- [ ] Spinner/Loader component
- [ ] Skeleton loading component
- [ ] Empty state component
- [ ] Error state component

#### Navigation
- [ ] Sidebar component
- [ ] Tabs component
- [ ] Breadcrumb component
- [ ] Pagination component
- [ ] Stepper/Wizard component

#### Data Display
- [ ] Table component
- [ ] Card component
- [ ] Badge component
- [ ] Tag component
- [ ] Avatar component
- [ ] List component
- [ ] Tree view component

### Layout Components

#### App Shell
- [x] Main app layout (header, sidebar, content)
- [ ] Resizable sidebar
- [ ] Collapsible sidebar
- [ ] Multi-panel layout (editor + right panels)
- [ ] Draggable panel dividers
- [ ] Fullscreen mode

#### Views
- [x] Welcome view
- [x] Editor view
- [ ] Project settings view (full implementation)
- [x] TM view (basic)
- [x] Glossary view (basic)
- [x] Git/Version view (basic)
- [ ] Settings view (full application settings)
- [ ] Help/About view
- [ ] Preferences dialog (OmegaT-style)

### Preferences/Settings (OmegaT Features)

#### General Preferences
- [ ] UI language selection
- [ ] Auto-save interval (default 3 minutes)
- [ ] Remember window size/position
- [ ] Recent projects count
- [ ] Confirm on exit

#### Editor Preferences
- [ ] Default editor font
- [ ] Font size
- [ ] Insert source on empty target
- [ ] Go to next untranslated after confirm
- [ ] Allow translation equal to source
- [ ] Tag validation behavior
- [ ] Tab behavior in editor

#### TM Preferences
- [ ] Fuzzy match threshold (default 30%)
- [ ] Maximum matches displayed (default 5)
- [ ] Match display sort order
- [ ] Stemming for matches
- [ ] Penalty for non-project TMs

#### Glossary Preferences
- [ ] Fuzzy matching for glossary
- [ ] Stemming for terms
- [ ] Case sensitivity
- [ ] Display layout

#### Machine Translation Preferences
- [ ] Auto-fetch MT on segment entry
- [ ] MT provider priority
- [ ] API timeout settings

#### Spell Checker Preferences
- [ ] Enable/disable spell checking
- [ ] Dictionary language selection
- [ ] Custom dictionary path

#### File Filters Preferences
- [ ] Global filter settings
- [ ] Enable/disable specific filters

#### Segmentation Preferences
- [ ] Global segmentation rules
- [ ] Language-specific rules

#### Appearance Preferences
- [ ] Color theme (light/dark)
- [ ] Highlight colors customization
- [ ] Font customization

### User Experience

#### Onboarding
- [ ] First-run welcome modal
- [ ] Feature tour/walkthrough
- [ ] Sample project for new users
- [ ] Quick start guide modal
- [ ] Keyboard shortcuts cheat sheet

#### Empty States
- [ ] No projects empty state (with CTA)
- [ ] No files in project empty state
- [ ] No TM matches empty state
- [ ] No glossary terms empty state
- [ ] No search results empty state
- [ ] No commits/versions empty state

#### Loading States
- [ ] App startup loading screen
- [ ] Project loading state
- [ ] File parsing loading state
- [ ] TM lookup loading state
- [ ] MT generation loading state
- [ ] Skeleton loaders for panels

#### Error Handling
- [ ] Global error boundary
- [ ] Error state components
- [ ] Retry actions for failed operations
- [ ] Offline mode indicator
- [ ] Connection lost handling

#### Notifications & Feedback
- [ ] Save confirmation toast
- [ ] Error toast with details
- [ ] Progress notifications (import, export)
- [ ] Success notifications
- [ ] Undo action in toasts

#### Accessibility
- [ ] Keyboard navigation for all interactive elements
- [ ] Focus visible indicators
- [ ] Focus trap in modals
- [ ] ARIA labels and roles
- [ ] Screen reader announcements
- [ ] Color contrast compliance (WCAG AA)
- [ ] Reduced motion support
- [ ] Tab order optimization

#### Responsive Design
- [ ] Minimum supported width (1024px)
- [ ] Panel collapse on smaller screens
- [ ] Touch-friendly targets (mobile future-proofing)

### Iconography
- [ ] Choose icon library (Lucide, Heroicons, or custom)
- [ ] Define icon sizes
- [ ] Status icons (translated, draft, locked, etc.)
- [ ] Action icons (save, delete, edit, etc.)
- [ ] Navigation icons
- [ ] File type icons
- [ ] TM source icons (Master, Project, Client)

---

## Cross-Cutting Concerns

### Performance

- [ ] Virtual scrolling for 1000+ segments (react-window)
- [ ] TM lookup <100ms for 100K TUs
- [ ] TM lookup <500ms for 500K TUs
- [ ] File parse time <5s for 10MB file
- [ ] Lazy loading of segment matches
- [ ] Background indexing with progress
- [ ] Debounced auto-save (300ms)
- [ ] Memoization of expensive computations
- [ ] Web worker for heavy operations
- [ ] Startup time optimization (<2s)

### Security

- [x] API key encryption (ChaCha20-Poly1305)
- [ ] Secure key storage (OS keychain integration via Tauri)
- [ ] E2E encryption for sync
- [ ] No telemetry/data collection (verify)
- [ ] Audit logging for sensitive operations
- [ ] Secure IPC (Tauri permissions)
- [ ] Input sanitization
- [ ] XSS prevention

### Internationalization (i18n)

- [ ] UI language selection
- [ ] UI strings externalization
- [ ] RTL language support (future)
- [ ] Date/time formatting per locale
- [ ] Number formatting per locale

### Testing

- [x] Unit tests for Android XML parser
- [ ] Unit tests for all file parsers
- [ ] Unit tests for TM engine
- [ ] Unit tests for fuzzy matching algorithms
- [ ] Unit tests for context matching
- [ ] Unit tests for QA rules
- [ ] Integration tests for Tauri IPC commands
- [ ] E2E tests for critical workflows (Playwright)
- [ ] Performance benchmarks
- [ ] Visual regression tests
- [ ] Accessibility tests (axe-core)

### Documentation

- [x] CLAUDE.md (AI assistant guidance)
- [x] PRD.md (Product requirements)
- [x] TDD.md (Technical design)
- [x] TODOLIST.md (This file)
- [ ] User documentation (getting started guide)
- [ ] Feature documentation
- [ ] Keyboard shortcut reference (printable)
- [ ] API documentation (if exposed)
- [ ] Contribution guide (CONTRIBUTING.md)
- [ ] Code of conduct
- [ ] Changelog (CHANGELOG.md)
- [ ] Architecture decision records (ADRs)

### Help Menu (OmegaT Features)

- [ ] User Manual (F1) - open documentation
- [ ] About dialog (copyright, license, version)
- [ ] Last Changes / Release Notes
- [ ] Application Log viewer
- [ ] Check for Updates
- [ ] Access Configuration Folder

### Application Logging (OmegaT Feature)

- [ ] Application log file
- [ ] Log viewer in Help menu
- [ ] Log levels (debug, info, warning, error)
- [ ] Log rotation (prevent unbounded growth)
- [ ] Include logs in bug reports

### Build & Distribution

- [x] Windows build (NSIS installer)
- [ ] Windows portable build (no install)
- [ ] Windows code signing
- [ ] macOS build (DMG)
- [ ] macOS code signing and notarization
- [ ] Linux build (AppImage)
- [ ] Linux build (deb package)
- [ ] Linux build (rpm package)
- [ ] Auto-update mechanism (Tauri updater)
- [ ] Update check on startup
- [ ] Release notes display
- [ ] Crash reporting (opt-in)

### DevOps

- [ ] CI/CD pipeline (GitHub Actions)
- [ ] Automated testing on PR
- [ ] Automated builds for all platforms
- [ ] Release automation
- [ ] Version management
- [ ] Dependency updates (Dependabot)

---

## Priority Order for Next Development Sprint

### Immediate (This Week)
1. [ ] Keyboard shortcuts implementation (Ctrl+Enter, Ctrl+Down/Up, Ctrl+1-5)
2. [ ] Tag visualization in source/target
3. [ ] TM match source indication (Master/Project/Client icons)
4. [ ] Segment status filtering dropdown
5. [ ] Design token setup (colors, typography, spacing)

### High Priority (Next 2 Weeks)
6. [ ] Common UI component library (Button, Input, Modal, Toast)
7. [ ] Virtual scrolling for large files
8. [ ] Context matching (101%/102%)
9. [ ] Glossary term highlighting in source
10. [ ] MT panel with provider selection

### Medium Priority (Next Month)
11. [ ] SDLXLIFF parser (Trados compatibility)
12. [ ] Spell check integration (Hunspell)
13. [ ] Batch QA check
14. [ ] Pre-translation (apply TM/MT)
15. [ ] Dark mode theme

### Lower Priority (Backlog)
16. [ ] Visual Git graph
17. [ ] Project templates
18. [ ] Analysis reports
19. [ ] 3P VCS integration (GitHub/GitLab push/pull)
20. [ ] Voice profiles
21. [ ] Fragment assembly (sub-segment matching)
22. [ ] Text shortcuts system
23. [ ] Matchboard (unified match display)
24. [ ] Context-aware terminology (C-3A)
25. [ ] Predictive typing

---

## Recently Completed

- [x] Android XML parser (strings.xml, plurals, string-arrays)
- [x] Import file modal with Jira-style UI
- [x] Export file modal with format selection
- [x] File export button in sidebar
- [x] Format auto-detection for imports
- [x] Full build verification (TypeScript + Rust + Tauri)

---

## Notes

### Design Inspiration
- **Jira/Atlassian**: Clean professional aesthetic, card-based UI, subtle shadows
- **GitKraken**: Visual version control graph, branch visualization
- **VS Code**: Panel management, command palette, keyboard-first
- **Linear**: Smooth animations, minimalist, focus on content
- **Notion**: Clean typography, pleasant empty states

### Technical Decisions to Make
- [ ] Icon library choice (Lucide vs Heroicons vs Phosphor)
- [ ] Animation library choice (Framer Motion vs CSS transitions)
- [ ] Virtual list library choice (react-window vs react-virtuoso)
- [ ] Rich text editing approach (for inline tags)

---

*Last Updated: January 8, 2026 (Comprehensive OmegaT/memoQ/CafeTran feature review)*
