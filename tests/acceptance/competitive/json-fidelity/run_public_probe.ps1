param([Parameter(Mandatory=$true)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..\..')).Path
$probePath = Join-Path $repoRoot 'crates\housecat-core\tests\json_fidelity_probe.rs'
$outputPath = [System.IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $probePath) { throw "Probe path already exists: $probePath" }
if (Test-Path -LiteralPath $outputPath) { throw "Output directory already exists: $outputPath" }
$previousOutput = $env:HOUSECAT_JSON_PROBE_OUTPUT
$copied = $false
Push-Location -LiteralPath $repoRoot
try {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'public_probe.rs') -Destination $probePath
    $copied = $true
    $env:HOUSECAT_JSON_PROBE_OUTPUT = $outputPath
    & cargo test --locked --offline -p housecat-core --test json_fidelity_probe -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw "Public JSON diagnostic failed with exit code $LASTEXITCODE" }
    $provenance = [ordered]@{
        reconstruction = $true
        commit = (& git rev-parse HEAD)
        probe_sha256 = (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash.ToLowerInvariant()
        note = 'Passing means evidence emission only; compare outputs against the independent fidelity oracle.'
    }
    $provenance | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $outputPath 'provenance.json') -Encoding utf8
} finally {
    if ($copied) { Remove-Item -LiteralPath $probePath }
    $env:HOUSECAT_JSON_PROBE_OUTPUT = $previousOutput
    Pop-Location
}
