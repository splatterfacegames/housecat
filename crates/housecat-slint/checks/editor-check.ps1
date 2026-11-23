# Drives housecat-slint with real key presses through jethaForge's
# tools/ui-harness and checks what the window shows. The database is checked
# afterwards by editor-check.sh, which is the entry point.
#
# Expects a database whose project 0 has one file with four untranslated
# segments. ASCII only: Windows PowerShell 5.1 reads a BOM-less file as ANSI.
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Database,
    [Parameter(Mandatory)][string]$HarnessDirectory,
    [string]$ReportPath
)

$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $HarnessDirectory 'UiHarness.psm1') -Force

$app = Start-HarnessApp -Path $Exe -Arguments @('--db', $Database, '--open-project', '0')
try {
    $edit = Find-HarnessElement -App $app -Name 'Target text' -ControlType Edit -TimeoutMs 15000
    Assert-Harness ([bool](Find-HarnessElement -App $app -NameLike 'Segment 1 of 4' -TimeoutMs 5000 -Optional)) 'the status bar shows segment 1 of 4 after the project opens' | Out-Null

    # Row 1: type, then confirm with Ctrl+Enter.
    Set-HarnessFocus $app $edit
    Send-HarnessText $app 'Good morning.'
    $typed = Wait-Harness -TimeoutMs 2000 -Until { (Get-HarnessText $edit) -eq 'Good morning.' }
    Assert-Harness ([bool]$typed) 'typed text appears in the target editor' "editor holds: $(Get-HarnessText $edit)" | Out-Null
    Assert-Harness ([bool](Find-HarnessElement -App $app -Name 'Unsaved' -TimeoutMs 1000 -Optional)) 'the status bar says Unsaved while typing is pending' | Out-Null

    Send-HarnessKeys $app 'ctrl+enter'
    $moved = Find-HarnessElement -App $app -NameLike 'Segment 2 of 4' -TimeoutMs 3000 -Optional
    Assert-Harness ([bool]$moved) 'Ctrl+Enter confirms and moves to the next untranslated segment' | Out-Null
    $empty = Wait-Harness -TimeoutMs 2000 -Until { (Get-HarnessText $edit) -eq '' }
    Assert-Harness ([bool]$empty) 'the editor shows the next segment''s empty target' "editor holds: $(Get-HarnessText $edit)" | Out-Null
    Assert-Harness ([bool](Find-HarnessElement -App $app -NameLike '1 reviewed*3 untranslated' -TimeoutMs 2000 -Optional)) 'the status bar counts one reviewed segment' | Out-Null

    # Row 2: type and leave it to autosave (800 ms after the last key).
    Set-HarnessFocus $app $edit
    Send-HarnessText $app 'The bridge was quiet.'
    $saved = Wait-Harness -TimeoutMs 15000 -Until { -not (Find-HarnessElement -App $app -Name 'Unsaved' -TimeoutMs 100 -Optional) }
    Assert-Harness ([bool]$saved) 'autosave clears the Unsaved marker without a key press' | Out-Null

    # Esc to the grid, Down to row 3, Enter to edit, type, save with Ctrl+S.
    Send-HarnessKeys $app 'esc'
    Send-HarnessKeys $app 'down'
    Assert-Harness ([bool](Find-HarnessElement -App $app -NameLike 'Segment 3 of 4' -TimeoutMs 3000 -Optional)) 'Esc then Down moves the grid selection to segment 3' | Out-Null
    Send-HarnessKeys $app 'enter'
    $focused = Wait-Harness -TimeoutMs 2000 -Until { $now = Get-HarnessFocused; $now -and $now.Name -eq 'Target text' }
    Assert-Harness ([bool]$focused) 'Enter in the grid puts the focus in the target editor' | Out-Null
    Send-HarnessText $app 'Halcyon sails before dawn.'
    Send-HarnessKeys $app 'ctrl+s'
    $saved = Wait-Harness -TimeoutMs 3000 -Until { -not (Find-HarnessElement -App $app -Name 'Unsaved' -TimeoutMs 100 -Optional) }
    Assert-Harness ([bool]$saved) 'Ctrl+S saves at once' | Out-Null

    # Back up to row 2: the autosaved text is what the editor shows.
    Send-HarnessKeys $app 'esc'
    Send-HarnessKeys $app 'up'
    $back = Wait-Harness -TimeoutMs 3000 -Until { (Get-HarnessText $edit) -eq 'The bridge was quiet.' }
    Assert-Harness ([bool]$back) 'returning to segment 2 shows its saved text' "editor holds: $(Get-HarnessText $edit)" | Out-Null
} finally {
    Stop-HarnessApp $app
}
exit (Complete-Harness -Path $ReportPath)
