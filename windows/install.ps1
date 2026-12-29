# Builds Squiggle, installs it for this user and starts it. -Remove takes it off again and keeps the gestures.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Squiggle'
$program = Join-Path $folder 'squiggle.exe'
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Squiggle.lnk'

if (-not $Remove) {
    Push-Location $PSScriptRoot
    try {
        cargo build --release --bin squiggle
        if ($LASTEXITCODE -ne 0) { throw 'The build failed, so nothing was changed.' }
    } finally { Pop-Location }
}

Get-Process squiggle -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $program } | ForEach-Object {
    Stop-Process -Id $_.Id -Force
    $_.WaitForExit(3000) | Out-Null
}

if ($Remove) {
    Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Squiggle -ErrorAction SilentlyContinue
    foreach ($file in $program, $shortcut) { if (Test-Path $file) { Remove-Item $file } }
    'Squiggle is removed. Your gestures are still in ' + (Join-Path $env:APPDATA 'Squiggle')
    return
}

New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'target\release\squiggle.exe') $program -Force
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $program
$link.WorkingDirectory = $folder
$link.Description = 'Draw on the touchpad to run shortcuts'
$link.Save()
Start-Process $program
"Squiggle is installed and running from $program"
