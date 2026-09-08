# Native restart-recovery database fixtures

This generator emits fresh, on-disk SQLite databases for an independent native
restart-recovery oracle. It contains no native application launch or native
command call. Every dispatch, operation, receipt, discovery result, resume,
acknowledgement, and undo expectation comes from public `housecat-core` batch
APIs. The only SQL setup creates the minimal project, file, and segment rows;
it never inserts or edits operation, dispatch, receipt, or journal rows.

The generated directory contains three SQLite databases and
`native-recovery-manifest.json`:

- `pending-grid.sqlite`: a valid grid propagation whose final completion was
  interrupted by a test-only trigger after durable staging. The trigger is
  dropped before backup, so a native process can resume the stored operation.
- `completed-applied.sqlite`: a completed, applied scoped direct propagation
  that remains unacknowledged and has a `Ready` latest propagation.
- `completed-rejected.sqlite`: a completed, legitimate core rejection for an
  empty direct batch that remains unacknowledged.

For each database, the manifest records the exact operation IDs, actual
prelaunch ledger rows and recovery response, and actual core-generated states
after resume, acknowledgement, and applicable undo. The generator stages each
fixture in a disposable file-backed `Database::new` database, which executes
normal startup migrations before any operation is created. It backs up the
prelaunch database before deriving later expected states, then reopens every
backup through `Database::new` and checks that canonical ledger rows and the
recovery response stayed identical. The exported database remains exactly at
the native process's starting state; the temporary source database and its
WAL/SHM companions are removed afterward.

Run only after acquiring the Cargo target lease, with a fresh absolute output
directory:

```powershell
tests/acceptance/competitive/native-recovery-fixtures/run_probe.ps1 `
  -OutputDirectory C:\temp\housecat-native-recovery
```

The runner requires a clean tracked source tree, creates its temporary core
integration test with create-new semantics, removes only that file, and writes
provenance beside the output. Provenance records the integration commit/tree,
probe, runner, batch-service and database-backup hashes, plus Cargo's result.
It rejects existing output directories rather than overwriting fixture evidence.
