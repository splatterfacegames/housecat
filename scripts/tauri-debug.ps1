# Tauri Debug Launch Script
# Enables remote debugging so Chrome DevTools can connect to the webview
#
# Usage: .\scripts\tauri-debug.ps1
# Then in Chrome, go to: chrome://inspect/#devices
# Click "Configure..." and add localhost:9222

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"

Write-Host "Starting Tauri with remote debugging on port 9222..." -ForegroundColor Cyan
Write-Host ""
Write-Host "To connect:" -ForegroundColor Yellow
Write-Host "  1. Open Chrome and go to: chrome://inspect/#devices" -ForegroundColor White
Write-Host "  2. Click 'Configure...' and add: localhost:9222" -ForegroundColor White
Write-Host "  3. Wait for the HouseCat target to appear" -ForegroundColor White
Write-Host "  4. Click 'inspect' to open DevTools" -ForegroundColor White
Write-Host ""

# Change to project root
Set-Location $PSScriptRoot\..

# Run Tauri in dev mode
npm run tauri:dev
