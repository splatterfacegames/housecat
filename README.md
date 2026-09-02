# HouseCat

A local-first Computer-Assisted Translation (CAT) tool for independent translators and
localizers, built with Tauri 2, React 19 and Rust.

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
the platform application data directory (`logs/` beside `housecat.db`); use
Settings > Open log folder to retrieve them for bug reports.

## Requirements

- Node.js 20+
- Rust 1.88+ (the minimum supported Rust version; stable)
- Platform dependencies for Tauri 2 — see the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/). On Debian/Ubuntu:

  ```bash
  sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev build-essential curl wget file libssl-dev pkg-config
  ```

## Development

```bash
npm install
npm run tauri:dev      # desktop app with hot reload
npm run dev            # frontend only, in a browser (see "Browser mode" below)
```

Checks (all of these run in CI):

```bash
npm run typecheck
npm run lint
npm test
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
```

### Browser mode

`npm run dev` serves the UI without a Rust backend, so API calls fall back to in-memory
fixtures. This exists for styling and layout work only: the fallbacks are compiled out of
production builds and throw instead of returning fabricated data, so a shipped build can
never quietly show mock projects or TM matches.

### First project walkthrough (LocJAM game)

HouseCat works well for game localization. To try a complete small project, download the
external LocJAM example kit first, then:

1. Start HouseCat and choose **Create project** on the empty Projects screen. Use the source and
   target languages for the game (for example, English → Japanese).
2. Open the project, choose **Import file**, and select the LocJAM `.lua` string table from your
   game kit. HouseCat creates segments while preserving the source file structure.
3. Open **Translation Memory** and create or import a **Project TM** for this job. If you have a
   personal corpus, create a **Master TM** separately; it is read-only during projects and is
   never included in client deliverables.
4. Translate in the editor. TM matches appear beside each segment, QA panels flag issues, and
   **Ctrl/Cmd + Enter** confirms a segment and moves to the next one.
5. Use **Ctrl/Cmd + Shift + S** to create a checkpoint as you work. The built-in version control
   lets you review changes and return to a known point before exporting.
6. When the game is ready, choose **Export** from the project. Only the project work is exported;
   your Master TM remains protected. The format-specific LocJAM details are in
   [the game localization guide](docs/game-localization.md).

Press **Ctrl/Cmd + K** and search for “Keyboard Shortcuts” at any time, or use the Help button in
the header for the in-app reference.

## Building a release

```bash
npm run tauri:build
```

Bundles are written to `src-tauri/target/release/bundle/` (`.msi`/`.exe` on Windows,
`.dmg`/`.app` on macOS, `.deb`/`.AppImage`/`.rpm` on Linux). Bundles are unsigned by
default. See [docs/releasing.md](docs/releasing.md) for the tagged release workflow,
clean-machine checklist, and signing/notarization policy.

## Layout

```
src/               React frontend (components, Zustand stores, lib/api.ts IPC bindings)
src-tauri/src/     Rust backend
  commands/        Tauri IPC handlers
  core/            TM engine, fuzzy matching, segmentation, QA
  db/              SQLite repositories (FTS5-backed search)
  parser/          File format parsers
  git/             Version control
  mt/              Machine translation providers
```

See [CLAUDE.md](CLAUDE.md) for conventions when extending any of these.

