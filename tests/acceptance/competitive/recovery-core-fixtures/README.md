# Core-generated recovery fixtures

`probe.rs` emits one collection of recovery records through the public
`housecat-core` direct, grid, undo, discovery, resume, and acknowledgement
APIs. It does not hand-author an API response. Each fixture starts with a real
project, file, and segments using fixed canonical UUIDs, then creates and
acknowledges a valid propagation so every subsequent recovery response carries
an actual `latest_propagation` record.

For every business-invalid request, the probe installs a test-only SQLite
trigger before the core tries to mark its staged dispatch complete:

```sql
CREATE TRIGGER fail_dispatch_completion
BEFORE UPDATE OF state ON operation_dispatches
BEGIN SELECT RAISE(ABORT, 'fixture completion failure'); END;
```

The failed public apply leaves the exact durable request Pending. The probe
drops only that trigger, discovers the Pending record, resumes the same ID,
discovers the Completed rejection, acknowledges it, and records the final
post-ack discovery. The output therefore preserves exact serde request shapes,
including `SegmentPatch` `Keep` defaults, and carries core-produced rejection
codes/messages and latest-propagation records.

The collection covers empty direct batches; negative direct donor and target
revisions; empty grids and groups; duplicate grid donors and targets; negative
grid donor and target revisions; and self-referential undo. It is evidence for
the recovery store's legitimate Pending/Completed Rejected branches. It does
not prove the desktop binding, store publication, or a public recovery UI.

After acquiring the Cargo target lease, run from PowerShell with a fresh,
absolute output directory:

```powershell
tests/acceptance/competitive/recovery-core-fixtures/run_probe.ps1 `
  -OutputDirectory C:\temp\housecat-recovery-core-fixtures
```

The runner requires a clean tracked worktree, copies the probe into
`crates/housecat-core/tests` using create-new semantics, and removes only that
temporary source. It emits `recovery-core-fixtures.json` and a provenance file
that records the integration commit/tree, probe, runner and batch-core hashes,
Cargo exit code, and whether the pinned tree stayed unchanged. Existing output
directories and existing temporary test files are rejected rather than reused.
