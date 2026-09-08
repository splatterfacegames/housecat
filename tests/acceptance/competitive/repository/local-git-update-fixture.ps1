[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

function Invoke-Git {
    param([Parameter(Mandatory = $true)][string[]]$Arguments)
    & git @Arguments
    if ($LASTEXITCODE -ne 0) { throw "git $($Arguments -join ' ') exited $LASTEXITCODE" }
}

function Set-TestIdentity {
    param([Parameter(Mandatory = $true)][string]$Repository)
    Invoke-Git @('-C', $Repository, 'config', 'user.name', 'HouseCat fixture')
    Invoke-Git @('-C', $Repository, 'config', 'user.email', 'fixture@housecat.local')
}

function Write-Resource {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Content)
    [System.IO.File]::WriteAllText($Path, $Content, [System.Text.UTF8Encoding]::new($false))
    $xml = [xml]$Content
    if (@($xml.xliff.file.body.'trans-unit').Count -lt 1) { throw "missing units in $Path" }
}

$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("housecat-l13-repository-" + [guid]::NewGuid().ToString('N'))
$origin = Join-Path $tempRoot 'origin.git'
$upstream = Join-Path $tempRoot 'upstream'
$translator = Join-Path $tempRoot 'translator'
$resourceA = 'locale/a.xlf'
$resourceB = 'locale/b.xlf'
$resourceC = 'locale/c.xlf'
$initialA = @'
<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2"><file source-language="en" target-language="ja" original="app"><body>
  <trans-unit id="app.open_file"><source>Open file</source><target></target></trans-unit>
</body></file></xliff>
'@
$initialB = @'
<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2"><file source-language="en" target-language="ja" original="app"><body>
  <trans-unit id="app.close_file"><source>Close file</source><target></target></trans-unit>
</body></file></xliff>
'@
$upstreamBUpdate = $initialB.Replace('Close file', 'Close the file')
$newC = @'
<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2"><file source-language="en" target-language="ja" original="app"><body>
  <trans-unit id="app.save_file"><source>Save file</source><target></target></trans-unit>
</body></file></xliff>
'@
$translatedATarget = [string]::new([char[]](0x30D5, 0x30A1, 0x30A4, 0x30EB, 0x3092, 0x958B, 0x304F))
$translatorBTarget = [string]::new([char[]](0x30ED, 0x30FC, 0x30AB, 0x30EB, 0x3067, 0x9589, 0x3058, 0x308B))
$upstreamBTarget = [string]::new([char[]](0x4E0A, 0x6D41, 0x3067, 0x9589, 0x3058, 0x308B))
$openATarget = '<trans-unit id="app.open_file"><source>Open file</source><target>'
$openBTarget = '<trans-unit id="app.close_file"><source>Close the file</source><target>'
$closeTargetUnit = '</target></trans-unit>'

try {
    Invoke-Git @('init', '--bare', '--initial-branch=main', $origin)
    Invoke-Git @('clone', $origin, $upstream)
    Set-TestIdentity $upstream
    New-Item -ItemType Directory -Path (Join-Path $upstream 'locale') | Out-Null
    Write-Resource (Join-Path $upstream $resourceA) $initialA
    Write-Resource (Join-Path $upstream $resourceB) $initialB
    Invoke-Git @('-C', $upstream, 'add', $resourceA, $resourceB)
    Invoke-Git @('-C', $upstream, 'commit', '-m', 'seed A and B')
    Invoke-Git @('-C', $upstream, 'push', 'origin', 'main')

    Invoke-Git @('clone', $origin, $translator)
    Set-TestIdentity $translator
    $translatorA = Join-Path $translator $resourceA
    $translatorB = Join-Path $translator $resourceB
    $translatedA = ([System.IO.File]::ReadAllText($translatorA, [System.Text.Encoding]::UTF8)).Replace($openATarget + $closeTargetUnit, $openATarget + $translatedATarget + $closeTargetUnit)
    Write-Resource $translatorA $translatedA
    Invoke-Git @('-C', $translator, 'add', $resourceA)
    Invoke-Git @('-C', $translator, 'commit', '-m', 'translate A locally')

    Write-Resource (Join-Path $upstream $resourceB) $upstreamBUpdate
    Write-Resource (Join-Path $upstream $resourceC) $newC
    Invoke-Git @('-C', $upstream, 'add', $resourceB, $resourceC)
    Invoke-Git @('-C', $upstream, 'commit', '-m', 'upstream changes B and adds C')
    Invoke-Git @('-C', $upstream, 'push', 'origin', 'main')

    Invoke-Git @('-C', $translator, 'pull', '--no-rebase', 'origin', 'main')
    $aXml = [xml]([System.IO.File]::ReadAllText($translatorA, [System.Text.Encoding]::UTF8))
    $bXml = [xml]([System.IO.File]::ReadAllText($translatorB, [System.Text.Encoding]::UTF8))
    $cXml = [xml]([System.IO.File]::ReadAllText((Join-Path $translator $resourceC), [System.Text.Encoding]::UTF8))
    if ($aXml.xliff.file.body.'trans-unit'.target -ne $translatedATarget) { throw 'A translation was not retained' }
    if ($bXml.xliff.file.body.'trans-unit'.source -ne 'Close the file') { throw 'B update was not present' }
    if ($cXml.xliff.file.body.'trans-unit'.id -ne 'app.save_file') { throw 'C was not present' }
    Invoke-Git @('-C', $translator, 'merge-base', '--is-ancestor', 'origin/main', 'HEAD')

    $localTargetEdit = ([System.IO.File]::ReadAllText($translatorB, [System.Text.Encoding]::UTF8)).Replace($openBTarget + $closeTargetUnit, $openBTarget + $translatorBTarget + $closeTargetUnit)
    Write-Resource $translatorB $localTargetEdit
    Invoke-Git @('-C', $translator, 'add', $resourceB)
    Invoke-Git @('-C', $translator, 'commit', '-m', 'translator edits B target')

    $upstreamResource = Join-Path $upstream $resourceB
    $remoteTargetEdit = ([System.IO.File]::ReadAllText($upstreamResource, [System.Text.Encoding]::UTF8)).Replace($openBTarget + $closeTargetUnit, $openBTarget + $upstreamBTarget + $closeTargetUnit)
    Write-Resource $upstreamResource $remoteTargetEdit
    Invoke-Git @('-C', $upstream, 'add', $resourceB)
    Invoke-Git @('-C', $upstream, 'commit', '-m', 'upstream edits B target')
    Invoke-Git @('-C', $upstream, 'push', 'origin', 'main')

    & git -C $translator pull --no-rebase origin main
    if ($LASTEXITCODE -eq 0) { throw 'simultaneous B target edits unexpectedly merged cleanly' }
    $unmerged = & git -C $translator diff --name-only --diff-filter=U
    if ($LASTEXITCODE -ne 0 -or $unmerged -notcontains $resourceB) { throw 'expected unmerged resource was absent' }
    if (-not ([System.IO.File]::ReadAllText($translatorB, [System.Text.Encoding]::UTF8)).Contains('<<<<<<< HEAD')) { throw 'native Git markers absent' }
    Invoke-Git @('-C', $translator, 'merge', '--abort')

    [pscustomobject]@{ fixture = 'l13-local-git-update'; origin = 'local bare origin'; retained_translation = $aXml.xliff.file.body.'trans-unit'.target; changed_source = $bXml.xliff.file.body.'trans-unit'.source; new_unit = $cXml.xliff.file.body.'trans-unit'.id; simultaneous_target_edits = 'native Git conflict asserted and merge aborted' } | ConvertTo-Json -Compress
}
finally {
    if (Test-Path -LiteralPath $tempRoot) { Remove-Item -LiteralPath $tempRoot -Recurse -Force }
}
