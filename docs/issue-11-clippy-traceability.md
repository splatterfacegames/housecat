# Issue #11 Clippy traceability

The strict `cargo clippy --all-targets -- -D warnings` cleanup keeps only code
on supported parser and command paths. SDLXLIFF status/origin conversions are
used by its writer, YAML rebuilding is used by YAML export, and subtitle
timecode parsing is used while importing cues (with parser tests covering the
round trips). The previously test-only sync-encryption module had no command,
UI, or persistence consumer, so its module export and four dedicated
dependencies were removed until a supported sync feature is designed.
