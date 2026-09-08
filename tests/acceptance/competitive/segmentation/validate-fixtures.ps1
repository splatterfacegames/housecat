$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSCommandPath
$corpusPath = Join-Path $here 'corpus.json'
$srxPath = Join-Path $here 'external\loomchild-simple.srx'
$noticePath = Join-Path $here 'external\LOOMCHILD-NOTICE.md'

$corpus = Get-Content -Raw -Encoding utf8 $corpusPath | ConvertFrom-Json
if ($corpus.schema -ne 'housecat.segmentation-corpus/v1') { throw 'Unexpected corpus schema.' }
if ($corpus.cases.Count -lt 5) { throw 'Corpus must retain the five required boundary categories.' }
foreach ($case in $corpus.cases) {
    if ([string]::IsNullOrWhiteSpace($case.id)) { throw 'Case has no id.' }
    foreach ($side in @($case.source, $case.target)) {
        if ($side.expected.Count -lt 1 -or $side.current_core_source_derived.Count -lt 1) {
            throw "Case $($case.id) lacks expected or recorded current boundaries."
        }
    }
}

$xml = [System.Xml.XmlDocument]::new()
$xml.PreserveWhitespace = $true
$xml.Load($srxPath)
if ($xml.DocumentElement.LocalName -ne 'srx' -or $xml.DocumentElement.GetAttribute('version') -ne '2.0') {
    throw 'External fixture is not an SRX 2.0 document.'
}
if (-not (Select-String -LiteralPath $noticePath -Pattern 'MIT License' -Quiet)) {
    throw 'External fixture redistribution notice is missing.'
}

# Hash the upstream UTF-8/LF representation so Git's Windows checkout conversion
# does not make an unmodified fixture look altered.
$canonicalSrx = (Get-Content -Raw -Encoding utf8 $srxPath) -replace "`r`n", "`n"
$actualHash = ([System.Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($canonicalSrx)) | ForEach-Object ToString x2) -join ''
$expectedHash = 'd29bbfc6dc4e8c7e91fef40bba03f36b1e421f7b06902ed510cbd995aac6c5c4'
if ($actualHash -ne $expectedHash) { throw "External fixture SHA-256 mismatch: $actualHash" }

Write-Output 'segmentation fixtures: valid'
