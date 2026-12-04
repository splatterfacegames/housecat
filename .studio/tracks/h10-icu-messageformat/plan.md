# Execution Plan — H-10 ICU MessageFormat Parser, Validator, Action & Slint Editor

## Steps

- [ ] **Step 1** (`lane: code`, `mode: amazon-ergo`): Implement `crates/housecat-core/src/core/icu.rs` (lossless parser, serializer, locale validator, preview renderer) + unit tests, wire into `services/plurals.rs`, `services/actions/plural.rs` (`segment_icu_branch_edit`), `core/qa_engine.rs`, and `crates/housecat-headless/tests/mcp_stdio.rs`.
  - **Allowed files:** `crates/housecat-core/src/core/mod.rs`, `crates/housecat-core/src/core/icu.rs`, `crates/housecat-core/src/core/qa_engine.rs`, `crates/housecat-core/src/services/plurals.rs`, `crates/housecat-core/src/services/actions/plural.rs`, `crates/housecat-core/src/services/actions/mod.rs`, `crates/housecat-core/tests/**`, `crates/housecat-headless/tests/mcp_stdio.rs`
  - **Checks:**
    - `cargo test --workspace --locked`
    - `cargo clippy --workspace --all-targets --locked -- -D warnings`

- [ ] **Step 2** (`lane: code`, `mode: amazon-ergo`): Wire ICU branch editing & previews into `crates/housecat-slint/src/plurals.rs`, `crates/housecat-slint/src/main.rs`, `crates/housecat-slint/ui/plurals.slint`, and add the H-10 ICU selftest step in `crates/housecat-slint/src/selftest.rs`.
  - **Allowed files:** `crates/housecat-slint/src/plurals.rs`, `crates/housecat-slint/src/main.rs`, `crates/housecat-slint/ui/plurals.slint`, `crates/housecat-slint/src/selftest.rs`, `docs/goal-status.md`
  - **Checks:**
    - `cargo fmt --all -- --check`
    - `cargo test --manifest-path crates/housecat-slint/Cargo.toml --locked`
    - `cargo clippy --manifest-path crates/housecat-slint/Cargo.toml --all-targets --locked -- -D warnings`
    - `cargo build --manifest-path crates/housecat-slint/Cargo.toml --locked`
    - `xvfb-run -a` selftest run of `housecat-slint --selftest <tmp-dir>` (inside `./target/selftest-icu`, deleted before commit)
