# Changelog

## Unreleased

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
