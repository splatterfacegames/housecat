# L13 local repository update fixture

`local-git-update-fixture.ps1` creates a disposable bare Git origin and two
clones below the system temporary directory. It never contacts a network
remote and removes its temporary directory after the assertions pass or fail.

The fixture keeps ordinary source update behavior separate from conflict:

1. `translator` commits the target for stable unit `app.open_file` (A).
2. `upstream` changes `app.close_file` (B) and adds `app.save_file` (C).
3. `translator` pulls. Git retains A's target and exposes changed B and new C.
4. Both clones edit B's target. `translator` pulls and Git must stop with an
   unmerged `locale/b.xlf`; the script asserts conflict markers then aborts.

Run from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tests\acceptance\competitive\repository\local-git-update-fixture.ps1
```

The oracle is the exit status and JSON summary. It validates generated XLIFF
with PowerShell's .NET XML reader and checks the Git graph and conflict index.
This is synthetic local-Git evidence, not a HouseCat adapter or competitor run.
