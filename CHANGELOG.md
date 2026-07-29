# Changelog

## Unreleased

### Character voice

- Model characters as owning ordered narrative phases, each carrying a character card and a distilled voice spec; segments are attributed to a speaker and a phase
- Demote a 100% TM match that came from a different character or phase to `exact_out_of_voice`, shown with its original score rather than applied automatically — the same line from a character's earlier arc is the wrong voice
- Mark phase boundaries explicitly, never by inference, recording who decided and why, and reporting exactly which segments were restamped
- Read speaker tags from WebVTT voice spans, a configurable CSV column, common game-script conventions, and optionally PO `msgctxt`; an absent, malformed or ambiguous tag yields no speaker rather than a wrong one
- Import SillyTavern V1/V2/V3 character cards as phases; existing file-based cards ingest into the database without being deleted
- Drive all of it headlessly via `housecat-headless voice` or the eleven `voice_*` MCP tools
- Revive the CSV parser, which was dead uncompiled code, and add a game-script parser
- Fix: file export discarded everything a parser captured per segment, so exported subtitles carried entirely invented timecodes
- Fix: every TM match badge in the app rendered `undefined%`, because the TypeScript type and the Rust payload disagreed on field names
- Fix: deleting a character card group deleted the card files from disk

### Headless

- Split the codebase into a cargo workspace: `housecat-core` holds all logic with no Tauri dependency, `src-tauri` is a thin desktop shell over it
- Add `housecat-headless`, a JSON-in/JSON-out CLI and an MCP server (26 tools over stdio) driving the same core, so HouseCat can be operated by an LLM without the desktop window
- Share one implementation of pre-translation, TM matching, git diffing, and TMX import/export between the desktop app and the headless binary; the two had drifted apart
- Fix: the headless binary opened an empty database of its own instead of the app's
- Fix: malformed TM ids were silently dropped rather than reported, so a typo produced a confident "no matches" for text that was in the TM
- Fix: file diffs paired segments positionally, reporting a mass change when a single line was inserted
- Fix: CLI commands emitted hand-built JSON that was invalid whenever a Windows path appeared in it

### Machine translation

- Make OpenAI-compatible APIs the default LLM protocol for chat and batch translation
- Support LM Studio and custom OpenAI-compatible endpoints in commit-message suggestions
- Keep custom endpoint API keys in the OS credential store and migrate legacy browser-stored keys
- Remove frontend lint warnings and align provider labels with actual endpoint behavior

## 0.1.0 — 2026-06-10

First production-hardened cut.

### Features
- Dual TM system (Master/Project/Client) with context matches and fuzzy lookup
- Editor with virtualized segment grid, auto-propagation, QA checks, glossary highlighting
- File formats: XLIFF 1.2/2.0, SDLXLIFF, TMX, JSON i18n, YAML, PO, properties, SRT, VTT, Markdown, Android XML, RESX
- MT providers: DeepL, OpenAI, Ollama, LM Studio, and any OpenAI-compatible endpoint
- Embedded git: segment-level diffs, commit from app, restore translations from history, per-segment revert
- Glossary management view; character cards and translation prompts for LLM-assisted localization
- Batch translation with prompt templates, character/project context, Ollama or LM Studio backends

### Production hardening
- Automatic database backups on startup with rotation + manual "Back up now"
- API keys stored in the OS credential store (Windows Credential Manager / Keychain / libsecret)
- File logging via tauri-plugin-log (rotated, platform log dir)
- Parser round-trip test suite; 146 Rust tests; GitLab CI config
- Repaired test suite and fixed the bugs it exposed (DB timestamp panics,
  TMX source/target ordering, properties key escaping, QA bracket masking,
  segmentation abbreviation boundary, git diff untracked files)
- Dark theme fixes across settings and git panels; editor grid layout rebalance
