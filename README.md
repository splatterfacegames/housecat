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
- **Voice-aware matching** — characters have narrative *phases*, and a 100% match from the wrong phase is flagged rather than auto-applied, because the same line in a character's later arc is the wrong voice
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
cargo test --workspace       # Rust test suite (run from the repo root)
```

The repo is a cargo workspace with three crates:

| Crate | Role |
|---|---|
| `crates/housecat-core` | All the logic: models, database, TM engine, parsers, git, MT providers. No Tauri dependency. |
| `src-tauri` | The desktop shell. Tauri commands are thin wrappers over core. |
| `crates/housecat-headless` | A CLI and MCP server over the same core. |

Both front ends call the same `housecat_core::services` functions, so the desktop
app and a script cannot drift apart in behavior.

## Headless / driving HouseCat with an LLM

HouseCat can be driven without the desktop window, either as a JSON-in/JSON-out
CLI or as an MCP server that an LLM client connects to.

```bash
cargo build --release -p housecat-headless
```

By default it opens **the same database the desktop app uses**, so a headless
session sees your real projects. Point it somewhere else with `--db` or
`HOUSECAT_DB` — do that for experiments:

```bash
housecat-headless --db /tmp/scratch.db project create Demo ja en /tmp/demo
```

Every command prints JSON to stdout and diagnostics to stderr, so output pipes
straight into `jq` and a non-zero exit means failure:

```bash
housecat-headless project list | jq '.[].name'
housecat-headless segment list <project-uuid> --status draft
housecat-headless tm matches "Hello, world" en ja <tm-uuid> <project-uuid>
housecat-headless file import <project-uuid> ./strings.xlf
```

Command groups: `project`, `file`, `segment`, `tm`, `glossary`, `pretranslate`,
`mt`, `qa`, `git`, `character`, `context`, `prompt`, `db`, `mcp`. Add `--help` to
any of them.

### MCP server

`housecat-headless mcp` speaks the Model Context Protocol over stdio, exposing 37
tools covering projects, segments, TM lookup, glossaries, QA, characters,
prompts, pre-translation, MT, file import/export, git checkpoints, and the voice
model. Call `project_open` once and later tools may omit `project_id`.

For Claude Desktop or any MCP client, register it as:

```json
{
  "mcpServers": {
    "housecat": {
      "command": "/absolute/path/to/housecat-headless",
      "args": ["mcp"]
    }
  }
}
```

Add `"--db", "/path/to/scratch.db"` before `"mcp"` to keep an agent away from
your real corpus.

MT API keys are resolved from `--api-key`, then `HOUSECAT_DEEPL_API_KEY` /
`HOUSECAT_OPENAI_API_KEY` / `HOUSECAT_OPENAI_COMPATIBLE_API_KEY`, then the OS
credential store — the same entries the desktop app writes, so keys saved in
Settings work headlessly with no extra setup.

## Character voice

A character's voice changes across a story. HouseCat models a character as
owning several **phases**, each phase carrying a character card and a distilled
voice spec, and a segment is attributed to a speaker and a phase.

This changes what a translation memory match means. A 100% match whose
translation unit came from a different phase is the same words in the wrong
voice, so it is demoted to `exact_out_of_voice` and shown with its original
score rather than applied automatically. Context matches at 101% and 102% are
untouched — identical surrounding text means the same scene.

Where a phase begins is **never inferred from the text**. Heuristic detection
would drift and silently poison translations, so a boundary is always an
explicit decision by a translator or an agent, recorded with who made it and
why, and reversible. Marking one reports exactly which segments it restamped.

Voice is off by default (`ProjectSettings.voice.enabled`), and a project with no
character data matches exactly as it always did.

Speaker tags are read from WebVTT `<v Speaker>` spans, a configurable CSV
column, common game-script conventions (`Name: text`, `【Name】text`,
`Name「text」`), and optionally PO `msgctxt`. A parser never guesses: an absent,
malformed, or ambiguous tag yields no speaker rather than a wrong one.
SillyTavern V1/V2/V3 character cards import as phases.

Drive it headlessly with `housecat-headless voice --help`, or from an LLM with
the `voice_*` MCP tools.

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
