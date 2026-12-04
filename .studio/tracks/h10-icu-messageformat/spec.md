# Track: H-10 ICU MessageFormat Parser, Validator, Action & Slint Editor

- **Slug:** `h10-icu-messageformat`
- **Program Lane:** `tooling`
- **Distribution Targets:** `github`
- **Locked:** `2026-12-04`
- **Journey:** `H-10` (completes the final deferred item: *"ICU messages not yet"*)

## Goal & Feel

Complete full ICU MessageFormat support across HouseCat core, QA, the single action registry (CLI + MCP), and the Slint `PluralPane`, so translators working on JSON, ARB, YAML, XLIFF, Android XML, RESX, or PO files containing ICU `{arg, plural, ...}`, `{arg, selectordinal, ...}`, and `{arg, select, ...}` messages get the exact same per-branch editing, locale validation, count/option preview, and lossless round-trip export that PO `msgstr[N]` entries already have.

## Non-Goals / Guardrails

- **Zero SQLite schema/DDL changes** (keep archive format 3 and the 35/39 table classification untouched). ICU messages remain stored in `Segment.target` (with `target_present`), so every existing lossless format exporter (JSON, XLIFF, SDLXLIFF, Android XML, HTML, YAML, `.properties`, RESX, PO) exports valid ICU messages without touching parser skeletons.
- **Zero regressions** in existing PO `msgstr[N]` plural editing, `actions_registry.rs`, `mcp_stdio.rs`, or the 29/29 Slint selftest journeys.
- **No React / Tauri references** (deleted in PR #72).
- **One action registry:** All writes go through `services::actions` with `dry_run`, `changed`, idempotency, and `{ error, next }` refusals. Keep `mcp_stdio.rs` tool-list assertions updated and passing.
- **No external crate bloat:** Implement the ICU MessageFormat parser/serializer cleanly in pure Rust with zero new `Cargo.toml` dependencies (so `--locked` continues to pass without touching `Cargo.lock`).

## Architecture & Exact Requirements

### 1. Core ICU MessageFormat Module (`crates/housecat-core/src/core/icu.rs`)
- Parse ICU MessageFormat strings into a lossless AST preserving outer prefix/suffix text, escaped apostrophes (`'...'` and `''`), nested braces, optional `offset:N`, and every top-level `plural`, `selectordinal`, and `select` block:
  - `IcuKind`: `Plural`, `SelectOrdinal`, `Select`
  - `IcuBranch`: `{ selector: String, text: String }` (e.g. `=0`, `one`, `few`, `many`, `other`, `male`, `female`)
  - `IcuBlock`: `{ argument: String, kind: IcuKind, offset: Option<u32>, branches: Vec<IcuBranch> }`
- Lossless `replace_branch(message: &str, argument: &str, selector: &str, new_text: &str) -> Result<String, IcuError>` and `upsert_branch(...)` that update the specified branch text (or insert a missing required locale branch before `other`) while keeping outer prefix/suffix, `offset:N`, other arguments, and sibling branches byte-for-byte intact.
- Locale-aware validation (`validate_icu(source: &str, target: &str, rule: Option<PluralRule>) -> Vec<String>`):
  - Syntax errors: unbalanced `{`/`}`, unclosed branch, missing `other` branch.
  - For `plural`: check required CLDR categories from `rule` (`one`, `few`, `many`, `other`, etc. — e.g. `ja` needs `other`; `en` needs `one` + `other`; `ru` needs `one` + `few` + `many` + `other`; `ar` needs all 6), flag empty required branches, and flag missing `#` or `{arg}` placeholder in `other` when the source `other` branch displays the count.
  - For `select`: verify target has `other` and matches source option keys (flagging missing or empty options).
- Preview renderer (`preview_icu(message: &str, rule: Option<PluralRule>) -> Vec<IcuPreview>`):
  - For `plural` / `selectordinal`: evaluate counts `0, 1, 2, 5` (honoring exact `=N` selectors first, then `offset:N` subtraction on `#`, then `rule.form_for(effective_count)` falling back to `other`).
  - For `select`: render each option key (`selector -> rendered text`).

### 2. Services, QA & Action Registry (`crates/housecat-core/src/services/plurals.rs`, `crates/housecat-core/src/core/qa_engine.rs`, `crates/housecat-core/src/services/actions/plural.rs`)
- Extend `services::plurals::read_unit` and `check_file` so that if a segment has no PO plural variants, it checks whether `segment.source` (or `segment.target`) contains an ICU `plural`/`selectordinal`/`select` block:
  - Project each ICU branch into `PluralUnit` (populate `forms` with branch selector names such as `count · one` / `count · other`, source branch text, target branch text — seeding required target-locale branches from `rule` when target is empty — plus `findings` and `preview`, and a metadata tag `kind: "po" | "icu"` + `icu_argument` + `icu_selector` on each form).
  - Keep all existing serialized JSON fields of `PluralUnit` / `PluralForm` / `PluralReport` backward-compatible (use `#[serde(default)]` / additive fields only).
- Add a registry write action **`segment_icu_branch_edit`** in `crates/housecat-core/src/services/actions/plural.rs` (journey `"H-10"`):
  - Params: `segment_id` (UUID), `argument` (string), `selector` (string), `text` (string), `dry_run` (optional bool), `operation_id` (optional UUID).
  - Parses current target (or initializes a target skeleton from source using target locale's required CLDR categories when target is empty), updates/inserts the branch via `core::icu`, validates syntax, and writes through `services::edit::apply_edit` (transactional dry-run rollback or clean preview when `dry_run: true`, returns `changed: false` when unchanged, `{ error, next }` on missing segment / non-ICU segment / invalid ICU syntax).
- Integrate `core::icu::validate_icu` into `core::qa_engine.rs` so QA (`F7` / `file_qa_check`) flags broken ICU syntax, missing required CLDR categories, or mismatched `select` keys on ICU segments.

### 3. Slint `PluralPane` & `--selftest` (`crates/housecat-slint/`)
- Update `crates/housecat-slint/src/plurals.rs` and `main.rs` so `Plurals::load` and `Plurals::save` seamlessly handle both PO plural forms (`segment_variant_edit`) and ICU MessageFormat branches (`segment_icu_branch_edit`), displaying per-branch source text, branch label, live findings, and count/option previews in `ui/plurals.slint` (and syncing the target editor text after saving an ICU branch).
- Add an `H-10` ICU selftest step in `crates/housecat-slint/src/selftest.rs`:
  - Import a JSON (or XLIFF) file containing `{count, plural, one {# lantern} other {# lanterns}}`, open it in the Slint window, verify `PluralPane` displays the ICU branch(es) for the target language, edit and save a branch through `PluralPane`, verify the preview & finding updates, and export the file confirming valid, round-tripped ICU syntax in the exported bytes.

## Acceptance Proof
- [ ] `cargo fmt --all -- --check` passes cleanly
- [ ] `cargo test --workspace --locked` passes (100% existing 1,636+ tests + new ICU unit, QA, JSON/XLIFF round-trip, and `segment_icu_branch_edit` registry/MCP tests)
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings` passes cleanly
- [ ] `cargo test --manifest-path crates/housecat-slint/Cargo.toml --locked` passes
- [ ] `cargo clippy --manifest-path crates/housecat-slint/Cargo.toml --all-targets --locked -- -D warnings` passes
- [ ] `xvfb-run -a` `housecat-slint --selftest <scratch-dir>` passes 100% including the new H-10 ICU step (0 Ctrl-loss)
