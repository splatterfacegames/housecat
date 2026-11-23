# Wave C1 — resources: TM, terminology and QA

Wave B closed at `510eda0` (the joint gate) with 1145 Rust and 835 frontend
tests green. C1 is the first Wave-C lane group and the largest: 120 of the
424 source requirements route to it.

| Lane | Scope | Requirements |
|---|---|---:|
| L04 | TM exchange, retrieval, policy, confirm-to-reuse | 44 |
| L05 | Multilingual terminology lifecycle and recognition | 45 |
| L03 | QA correctness and offline language checks | 31 |

Read beside this file: [C1-requirements.md](C1-requirements.md) (every routed
requirement, quoted) and [C1-scenarios.md](C1-scenarios.md) (the 33 parent
acceptance scenarios that reach C1, in full).

## Why these three run together

They are one dependency knot, and the plan's own lane text says so. L03's
terminology rules are inert without L05's recognizer ("Execute
preferred/missing/forbidden terminology rules with actual glossary context,
synonyms and locale-sensitive matching from L05"). L05's recognition semantics
are required to be *the same* semantics QA uses ("Use the same recognition
semantics for highlighting, autocomplete, QA and MT context"). L04's
confirm-to-TM is what makes a QA finding on a confirmed segment matter.

The failure mode to avoid is the one this codebase has already had: three
copies of a matching rule that drift. One recognizer, one match engine, one QA
service — each in `housecat-core`, each reached identically by desktop, CLI and
MCP. The B6 adapter gate exists to catch the copy; extend it as C1 lands.

## Ordering

1. **L05 recognition first.** It is the shared primitive. Nothing in L03's
   terminology rules can be honest before it, and its concept model is a
   schema question that must be settled before L03 or the frontend bind to it.
2. **L04 in parallel.** It shares no files with L05 and has its own gate
   (100,001-unit round trip, forbidden export refused through every adapter).
3. **L03 after L05's recognizer API is frozen**, consuming it — never
   reimplementing it.

## Standing constraints for every C1 slice

- Logic in `crates/housecat-core`; desktop, CLI and MCP are thin and must all
  reach it. An operation exposed in one adapter and not the others is not done.
- `SCHEMA_SQL` is the single DDL authority (L00-01). To add a table or column,
  add it there and nothing else. There is no migration arm to write, and no
  new version number for DDL.
- Nothing in `housecat-core` may `println!`.
- Presence is a pair. Any new read or write of a target carries
  `(target, target_present)`; deriving presence from text emptiness is the
  defect Wave B spent itself removing.
- A slice is finished when its parent acceptance scenario runs end to end.
  Backend-only completion is explicitly insufficient (EXECUTION.md, Wave C).

## Operational

- Disk: B: was at 67 GB free before this wave; the stale `target-a4` and
  `target-review-sdl-ab2df77` caches were removed, leaving 87 GB. A debug
  target costs 15-25 GB, so at most two worker targets may exist at once.
  `debug/incremental` under any target is always safe to delete.
- Worker targets: `B:\housecat\target-<slice>`; `--locked --offline`.
- Never `git stash` bare: the stack is shared across ~150 worktrees.
