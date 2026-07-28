# HouseCat

A desktop Computer-Assisted Translation (CAT) tool for independent localizers, built on local-first principles: your translation memories live on your machine, under your control.

## Why HouseCat

Professional CAT tools increasingly push translators toward cloud storage and subscription lock-in. HouseCat takes the opposite stance:

- **Translator sovereignty** — your career TM corpus is yours. The Master TM is protected from accidental export and never leaves your machine.
- **Local-first** — all data lives in a local SQLite database. No account, no telemetry, no cloud dependency.
- **Version control built in** — every project is a git repository (via embedded libgit2). Diff translations segment by segment, restore work from any commit, and revert individual segments from history.

## Features

- **Dual TM system** — a read-only Master TM (career corpus) alongside per-project working TMs, with client TMs quarantined and clearly marked in match results
- **Match hierarchy** — 102%/101% context matches, exact matches, and fuzzy matching (default threshold 75%)
- **File formats** — XLIFF 1.2/2.0, SDLXLIFF, TMX, JSON (i18n), YAML, PO/POT, SRT, VTT, Markdown, Android XML, RESX, Java properties
- **Machine translation** — pluggable providers: DeepL, OpenAI, local models via Ollama or LM Studio, and any OpenAI-compatible endpoint (vLLM, llama.cpp, LiteLLM, OpenRouter, ...)
- **QA checks** — bracket balance, placeholder/tag integrity, number and punctuation consistency, and more
- **Glossaries** — terminology management with TBX support
- **Translation history** — segment-level diffs against git history, restore translations across file format changes

## Tech Stack

| Layer | Technology |
|---|---|
| Frontend | React 19, TypeScript 5, TailwindCSS 4, Zustand, React Query |
| Shell | Tauri 2.0 (system webview) |
| Backend | Rust, Tokio |
| Storage | SQLite with FTS5 full-text search |
| Version control | libgit2 (git2-rs) |

## Development

Prerequisites: Node.js 20+, Rust (stable), and the [Tauri 2.0 prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```bash
npm install

npm run tauri:dev     # run the desktop app in dev mode
npm run tauri:build   # production bundle

npm run typecheck     # TypeScript validation
npm run lint          # ESLint
cd src-tauri && cargo test   # Rust test suite
```

## LLM and MT endpoints

HouseCat does not require Ollama. Its default local LLM protocol is the
OpenAI-compatible API used by LM Studio (`http://localhost:1234/v1`). You can
also enter any other OpenAI-compatible API root and model name, with an
optional API key, or explicitly select Ollama's native API.

The selected endpoint is used consistently by chat, batch translation, and
commit-message suggestions. API keys are stored in the operating system's
credential store rather than browser storage.

## Documentation

- [PRD.md](PRD.md) — product requirements, philosophy, roadmap
- [TDD.md](TDD.md) — technical design, API specs, security model
- [CLAUDE.md](CLAUDE.md) — codebase orientation for AI-assisted development

## License

[AGPL-3.0-or-later](https://www.gnu.org/licenses/agpl-3.0.html)
