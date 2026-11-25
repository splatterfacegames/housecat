# HouseCat

A local-first Computer-Assisted Translation (CAT) tool for independent translators and
localizers, built in Rust on jethaForge's Slint shell.

Projects, translation memories and glossaries live in SQLite databases on your own disk.
Local project data is not uploaded unless you invoke an external MT provider; then only the selected translation, context, and terminology needed for that request are sent. Master TMs are never written into client deliverables, and
projects can be versioned with the embedded git implementation.

- [PRD.md](PRD.md) — product requirements and philosophy
- [TDD.md](TDD.md) — technical design
- [docs/game-localization.md](docs/game-localization.md) — walkthrough: localizing a LÖVE/LocJAM game kit

## Features

- Segment editor with fuzzy/exact/context (100/101/102%) TM matching and concordance search
- Dual TM model: protected master TM, per-project TM, quarantined client TMs
- Glossary/termbase with term highlighting, QA engine (tags, numbers, punctuation, terminology)

- Machine translation via DeepL, OpenAI or a local Ollama instance
- Project version control (commit, branch, diff) with libgit2
- File formats: XLIFF 1.2/2.0, SDLXLIFF, TMX, TBX, gettext PO, Java `.properties`, RESX,
  JSON/YAML i18n, SRT/VTT, Markdown, DOCX, CSV, bilingual XLSX, and Lua string tables

## Updates and diagnostics

HouseCat currently ships without an automatic updater. Check the project's
release page manually for new versions. The desktop app writes rolling logs to
the platform application data directory (`logs/` beside `housecat.db`); attach
them to bug reports.

## Requirements

- Rust 1.95+ for the desktop app (`crates/housecat-slint`), 1.88+ for the core
  and the command line
- On Debian/Ubuntu, the desktop app needs `libfontconfig1-dev libxkbcommon-dev pkg-config`

## Development

```bash
cargo run --manifest-path crates/housecat-slint/Cargo.toml          # the desktop app
cargo run -p housecat-headless -- --help                            # the CLI and MCP server
```

Checks (all of these run in CI):

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
cargo test --manifest-path crates/housecat-slint/Cargo.toml
housecat-slint --selftest <an empty folder>     # every journey, on the real window
```

The desktop app is its own cargo workspace; see
[docs/slint-port.md](docs/slint-port.md) for why, and for the self-test.

### First project walkthrough (LocJAM game)

HouseCat works well for game localization. To try a complete small project, download the
external LocJAM example kit first, then:

1. Start HouseCat, press **Ctrl+K** and run **Start a project for this game**: a name, the
   source and target languages (for example `en` and `ja`), a folder, and optionally your
   career master memory. The project gets its own memory and a first checkpoint.
2. **Ctrl+K**, **Import a file**: the LocJAM `.lua` string table from your game kit. HouseCat
   creates segments while preserving the source file structure.
3. Your career corpus goes into a **master** memory (**Ctrl+K**, **Create a translation
   memory**, then **Import a TMX file into a memory**); it is read-only in projects and never
   included in client deliverables.
4. Translate in the editor. Memory matches appear beside each segment, QA flags issues
   (**F7**), and **Ctrl+Enter** confirms a segment and moves to the next one.
5. **Ctrl+K**, **Save a checkpoint** before a big change; **Compare** and **Roll back** return
   to it.
6. **Ctrl+K**, **Export this file** when the game is ready. Only project work is exported; your
   master memory remains protected. The format-specific LocJAM details are in
   [the game localization guide](docs/game-localization.md).

Every command is in the **Ctrl+K** palette and the menus, with its shortcut.

## Building a release

```bash
cargo build --release --manifest-path crates/housecat-slint/Cargo.toml
cargo build --release -p housecat-headless
```

Tagged releases build both on Linux, Windows and macOS and attach them to a draft release
with SHA-256 checksums; see [docs/releasing.md](docs/releasing.md).

## Layout

```
crates/housecat-core/      the logic: models, SQLite repositories, TM engine, QA, parsers,
                           git, MT providers, and services/actions (the action registry)
crates/housecat-headless/  the CLI and the MCP server, generated from the registry
crates/housecat-slint/     the desktop app on jethaForge's Slint shell
```

See [CLAUDE.md](CLAUDE.md) for conventions when extending any of these.

