# Initial TMX integrity delivery — 2026-09-08

This is an initial implementation slice of L04, not full rival/resource certification.

## Delivered behavior

- Desktop TMX import/export now calls the same core service as the CLI. The old desktop copies silently bypassed the shared implementation.
- Export rejects Master TMs in the service before artifact creation. Eligible memories use a complete, ordered SQLite read snapshot rather than the 100,000-unit fuzzy-candidate query; every stored language direction is included.
- Output is staged beside its destination, serialized, synced and atomically published. Failed publishing removes the staging artifact and preserves the existing destination.
- TMX TU properties, creation/change dates and creator survive serialization. A versioned `x-housecat:unit-v1` extension preserves exact timestamp precision, contexts, voice keys, provenance, usage, quality, tags and custom metadata. Local IDs are newly allocated on import and source/context hashes are recomputed, not trusted from a foreign database.
- Unknown nested portable metadata and corrupt/unsupported stored metadata fail explicitly before a successful artifact or partial import. A custom property colliding with the extension name survives inside the portable envelope.
- Mixed-source memories use the TMX `*all*` header; source/target regional variants stay distinct. Imports validate all units before one insertion transaction, so a late failure does not commit an earlier 500-row batch.

## Evidence

Root ran eight core service tests successfully, including actual export and reimport of 100,001 units, exact source/target/language-set comparison, distinct imported identities, Master policy refusal, metadata roundtrip, mixed-direction/regional variants and output-publish failure. The strengthened late SQL regression then passed with failure at row 501, beyond the old batch boundary, leaving zero units and an unchanged count.

Integrated focused suites passed: 11 QA tests and 15 TMX parser tests. Parser output is also read by the independent Python ElementTree verifier. Astra independently reviewed the service draft and found two data-loss cases (mixed direction and permissive metadata decoding); both were corrected and covered before this delivery.

The initial workspace check stopped because the fresh checkout lacked frontend `dist`. After clean `npm ci` and `npm run build` passed, root reran `cargo check --locked --workspace` at integration commit 68520f0: exit 0. Only the two existing headless dead-code warnings remained. This verifies compilation; native packaging and runtime/external acceptance remain separate.

## Remaining L04 gates

- Actual CLI/native policy invocation and native export/reimport observation; MCP TMX capability coverage must be added or explicitly inventoried, not assumed.
- Licensed external TMX consumers and supported dialect/inline-code coverage.
- Same-text units with different contexts/voices retain matching behavior after roundtrip, beyond metadata equality alone.
- Concurrent writer/snapshot fault fixture and injected mid-write/sync failure against an existing regular output file.
- Performance/memory/latency benchmarking. Current snapshot and parsed output are materialized in memory; no arbitrary truncation remains, but streaming/bounded-memory export is still work.
- Confirm-to-TM atomicity, advanced retrieval, resource policy expansion and every other L04 requirement remain open.

The production `tempfile` dependency is promoted from the already locked test dependency to provide cross-platform staged publishing; no new package version was introduced. Shared frontend library changes are not relevant to this domain-only slice.
