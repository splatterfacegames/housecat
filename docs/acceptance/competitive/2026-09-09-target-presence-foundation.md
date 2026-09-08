# Isolated target-presence foundation verification

The foundation remains on `attack/presence-foundation`, not integrated into the
released product. Source commits: b57299b,2c3931d,ffd9679,75ffc7c,c2912d2,20ef156.
Independent source review accepted20ef156 after three corrections. The later
6bc3f61 is only the MCP stdio test catalogue correction (root38d3ba3).
Artifacts: `B:\housecat\artifacts\attack\presence-foundation-01`.

- Initial full core run atffd9679:742 passed,5 failed out of747, session65766
  exit101. Historical-v9 tests accidentally constructed current-v10 databases.
- Independent review additionally found production issues: schema9 admission
  after SCHEMA_SQL, weak existing-column declaration validation, and backfill
  overwriting accepted present-empty state. Source corrections preserve v9
  preflight, reject incompatible declarations, and backfill only new columns.
- Corrected migration run at20ef156:56 passed,693 filtered out, session56059
  exit0. This includes the previously failing startup/backup cases and new
  exact declaration/mixed preexisting-column tests. Not a rerun of all749 tests.
- Desktop batch command tests at20ef156:11 passed,28 filtered out, session1156
  exit0, proving the changed Segment fixtures compile through the native adapter.
- Headless run session78188 passed48 unit tests and15 CLI integration cases,
  then failed its stdio catalogue assertion:37 expected versus39 implemented
  tools. This was an older test catalogue omitting existing TMX import/export,
  unrelated to presence. Root added those exact two names, retaining the exact
  catalogue assertion. Targeted stdio rerun at6bc3f61 passes1/1. All headless
  groups passed across those runs; no single wholly green full run is claimed.

Author formatting/diff checks and independent review cover migration atomicity,
version-last publication, fixed dispatch installed_schema9 provenance, checked
text/presence pairs, paired writers, immutable V1 shape, exact draft ack and
non-target preservation. These supplement runtime evidence, not replace it.

The required TS current-row/type/guard, versioned services and adapters, complete
archive codec/restore, preserved parser delivery and joint release gate remain
open. V1 staging/interleaving safety is assigned underL02-05C in a new worktree;
this accepted foundation must not be shipped on its own.
