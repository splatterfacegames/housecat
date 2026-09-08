param([Parameter(Mandatory=$true)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..\..')).Path
$testDirectory = (Resolve-Path -LiteralPath (Join-Path $repoRoot 'crates\housecat-core\tests')).Path
$probePath = [System.IO.Path]::GetFullPath((Join-Path $testDirectory 'json_fidelity_engine_probe.rs'))
$sourcePath = Join-Path $PSScriptRoot 'engine_probe.rs'
if (-not [System.IO.Path]::IsPathFullyQualified($OutputDirectory)) { throw 'OutputDirectory must be an absolute path' }
$outputPath = [System.IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $probePath) { throw "Probe path already exists: $probePath" }
if (Test-Path -LiteralPath $outputPath) { throw "Output directory already exists: $outputPath" }
$previousOutput = $env:HOUSECAT_JSON_ENGINE_PROBE_OUTPUT
$createdProbe = $false
Push-Location -LiteralPath $repoRoot
try {
    $testedCommit = (& git rev-parse HEAD)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine tested commit' }
    $trackedChanges = (& git status --porcelain --untracked-files=no)
    if ($LASTEXITCODE -ne 0 -or $trackedChanges) { throw 'Commit tracked changes before collecting immutable engine evidence' }
    $sourceBytes = [System.IO.File]::ReadAllBytes($sourcePath)
    $probeSha = (Get-FileHash -LiteralPath $sourcePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $enginePath = Join-Path $repoRoot 'crates\housecat-core\src\parser\json_preserved.rs'
    $engineSha = (Get-FileHash -LiteralPath $enginePath -Algorithm SHA256).Hash.ToLowerInvariant()
    # CreateNew is deliberate: a concurrent occupant must never be overwritten.
    $stream = [System.IO.File]::Open($probePath, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    $createdProbe = $true
    try { $stream.Write($sourceBytes, 0, $sourceBytes.Length) } finally { $stream.Dispose() }
    $env:HOUSECAT_JSON_ENGINE_PROBE_OUTPUT = $outputPath
    & cargo test --locked --offline -p housecat-core --test json_fidelity_engine_probe -- --nocapture
    $cargoExit = $LASTEXITCODE
    $finishedCommit = (& git rev-parse HEAD)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine commit after probe execution' }
    $finalTrackedChanges = (& git status --porcelain --untracked-files=no)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot check tracked state after probe execution' }
    $unchanged = $testedCommit -eq $finishedCommit -and -not $finalTrackedChanges -and
        $probeSha -eq (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash.ToLowerInvariant() -and
        $engineSha -eq (Get-FileHash -LiteralPath $enginePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if (Test-Path -LiteralPath $outputPath) {
        $provenance = [ordered]@{
            scope = 'internal_json_preserved_engine'
            public_route_exercised = $false
            tested_commit = $testedCommit
            finished_commit = $finishedCommit
            tracked_source_unchanged = $unchanged
            probe_sha256 = $probeSha
            engine_sha256 = $engineSha
            runner_sha256 = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash.ToLowerInvariant()
            cargo_exit_code = $cargoExit
            note = 'Emission only. Apply the unchanged Python Decimal/byte oracle separately. Root-array/scalar public admission expectations are not engine assertions.'
        }
        $provenanceBytes = [System.Text.UTF8Encoding]::new($false).GetBytes(($provenance | ConvertTo-Json -Depth 5))
        $provenancePath = Join-Path $outputPath 'engine-provenance.json'
        $provenanceStream = [System.IO.File]::Open($provenancePath, [System.IO.FileMode]::CreateNew)
        try { $provenanceStream.Write($provenanceBytes, 0, $provenanceBytes.Length) } finally { $provenanceStream.Dispose() }
    }
    if (-not $unchanged) { throw 'Source changed during probe execution; artifacts cannot certify the pinned commit' }
    if ($cargoExit -ne 0) { throw "Internal JSON engine evidence emission failed with exit code $cargoExit" }
} finally {
    try {
        if ($createdProbe) {
            # Only this successfully create-new file is eligible for cleanup.
            $resolvedProbe = [System.IO.Path]::GetFullPath($probePath)
            if ([System.IO.Path]::GetDirectoryName($resolvedProbe) -ne $testDirectory) { throw 'Temporary probe escaped its owned test directory' }
            Remove-Item -LiteralPath $resolvedProbe
        }
    } finally {
        $env:HOUSECAT_JSON_ENGINE_PROBE_OUTPUT = $previousOutput
        Pop-Location
    }
}
