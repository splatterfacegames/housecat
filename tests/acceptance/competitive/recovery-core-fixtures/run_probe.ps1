param([Parameter(Mandatory=$true)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..\..')).Path
$testDirectory = (Resolve-Path -LiteralPath (Join-Path $repoRoot 'crates\housecat-core\tests')).Path
$probePath = [System.IO.Path]::GetFullPath((Join-Path $testDirectory 'recovery_core_fixtures_probe.rs'))
$sourcePath = Join-Path $PSScriptRoot 'probe.rs'
if (-not [System.IO.Path]::IsPathFullyQualified($OutputDirectory)) { throw 'OutputDirectory must be an absolute path' }
$outputPath = [System.IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $probePath) { throw "Probe path already exists: $probePath" }
if (Test-Path -LiteralPath $outputPath) { throw "Output directory already exists: $outputPath" }
$previousOutput = $env:HOUSECAT_RECOVERY_CORE_FIXTURES_OUTPUT
$createdProbe = $false
Push-Location -LiteralPath $repoRoot
try {
    $testedCommit = (& git rev-parse HEAD)
    $testedTree = (& git rev-parse 'HEAD^{tree}')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine tested source tree' }
    $trackedChanges = (& git status --porcelain --untracked-files=no)
    if ($LASTEXITCODE -ne 0 -or $trackedChanges) { throw 'Commit tracked changes before collecting recovery evidence' }
    $sourceBytes = [System.IO.File]::ReadAllBytes($sourcePath)
    $probeSha = (Get-FileHash -LiteralPath $sourcePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $batchEditPath = Join-Path $repoRoot 'crates\housecat-core\src\services\batch_edit.rs'
    $batchEditSha = (Get-FileHash -LiteralPath $batchEditPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $segmentRepoPath = Join-Path $repoRoot 'crates\housecat-core\src\db\segment_repo.rs'
    $segmentRepoSha = (Get-FileHash -LiteralPath $segmentRepoPath -Algorithm SHA256).Hash.ToLowerInvariant()
    # CreateNew prevents a pre-existing or concurrently-created test source from being overwritten.
    $stream = [System.IO.File]::Open($probePath, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    $createdProbe = $true
    try { $stream.Write($sourceBytes, 0, $sourceBytes.Length) } finally { $stream.Dispose() }
    $env:HOUSECAT_RECOVERY_CORE_FIXTURES_OUTPUT = $outputPath
    & cargo test --locked --offline -p housecat-core --test recovery_core_fixtures_probe -- --nocapture
    $cargoExit = $LASTEXITCODE
    $finishedCommit = (& git rev-parse HEAD)
    $finishedTree = (& git rev-parse 'HEAD^{tree}')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine source tree after probe execution' }
    $finalTrackedChanges = (& git status --porcelain --untracked-files=no)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot check tracked state after probe execution' }
    $unchanged = $testedCommit -eq $finishedCommit -and $testedTree -eq $finishedTree -and -not $finalTrackedChanges -and
        $probeSha -eq (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash.ToLowerInvariant() -and
        $batchEditSha -eq (Get-FileHash -LiteralPath $batchEditPath -Algorithm SHA256).Hash.ToLowerInvariant() -and
        $segmentRepoSha -eq (Get-FileHash -LiteralPath $segmentRepoPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if (Test-Path -LiteralPath $outputPath) {
        $provenance = [ordered]@{
            scope = 'housecat_core_batch_recovery_fixture_emission'
            tested_commit = $testedCommit
            tested_tree = $testedTree
            finished_commit = $finishedCommit
            finished_tree = $finishedTree
            tracked_source_unchanged = $unchanged
            probe_sha256 = $probeSha
            batch_edit_sha256 = $batchEditSha
            segment_repository_sha256 = $segmentRepoSha
            runner_sha256 = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash.ToLowerInvariant()
            cargo_exit_code = $cargoExit
            note = 'Fixtures are emitted by public core direct, grid, undo, discovery, resume, and acknowledgement APIs. The SQLite trigger only forces completion failure after durable staging.'
        }
        $provenanceBytes = [System.Text.UTF8Encoding]::new($false).GetBytes(($provenance | ConvertTo-Json -Depth 6))
        $provenancePath = Join-Path $outputPath 'recovery-core-fixtures-provenance.json'
        $provenanceStream = [System.IO.File]::Open($provenancePath, [System.IO.FileMode]::CreateNew)
        try { $provenanceStream.Write($provenanceBytes, 0, $provenanceBytes.Length) } finally { $provenanceStream.Dispose() }
    }
    if (-not $unchanged) { throw 'Source changed during probe execution; artifacts cannot certify the pinned tree' }
    if ($cargoExit -ne 0) { throw "Recovery fixture emission failed with exit code $cargoExit" }
} finally {
    try {
        if ($createdProbe) {
            $resolvedProbe = [System.IO.Path]::GetFullPath($probePath)
            if ([System.IO.Path]::GetDirectoryName($resolvedProbe) -ne $testDirectory) { throw 'Temporary probe escaped its owned test directory' }
            Remove-Item -LiteralPath $resolvedProbe
        }
    } finally {
        $env:HOUSECAT_RECOVERY_CORE_FIXTURES_OUTPUT = $previousOutput
        Pop-Location
    }
}
