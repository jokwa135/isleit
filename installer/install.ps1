param(
    [switch]$Autostart,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\ISLEit'
$ExeDst = Join-Path $InstallDir 'isleit.exe'
$StartMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\ISLEit.lnk'
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

if ($Uninstall) {
    Get-Process isleit -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 300
    if (Test-Path $StartMenu) { Remove-Item -Force $StartMenu }
    Remove-ItemProperty -Path $RunKey -Name 'ISLEit' -ErrorAction SilentlyContinue
    if (Test-Path $InstallDir) { Remove-Item -Recurse -Force $InstallDir }
    Write-Host 'ISLEit uninstalled.'
    exit 0
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ExeSrc = Join-Path $ScriptDir 'isleit.exe'
if (-not (Test-Path $ExeSrc)) {
    $ExeSrc = Join-Path (Split-Path -Parent $ScriptDir) 'target\release\isleit.exe'
}
if (-not (Test-Path $ExeSrc)) {
    throw "isleit.exe not found next to install.ps1 or in target\release."
}

Get-Process isleit -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Force $ExeSrc $ExeDst

# Create Start Menu shortcut
$StartMenuDir = Split-Path -Parent $StartMenu
if (-not (Test-Path $StartMenuDir)) { New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null }
$wsh = New-Object -ComObject WScript.Shell
$sc = $wsh.CreateShortcut($StartMenu)
$sc.TargetPath = $ExeDst
$sc.WorkingDirectory = $InstallDir
$sc.IconLocation = "$ExeDst,0"
$sc.Save()

if ($Autostart) {
    if (-not (Test-Path $RunKey)) { New-Item -Path $RunKey -Force | Out-Null }
    Set-ItemProperty -Path $RunKey -Name 'ISLEit' -Value "`"$ExeDst`""
}

# Sync Rustyfiles add-on slot if Rustyfiles is installed
$RfAddonsRoot = Join-Path $env:LOCALAPPDATA 'rustyfiles-addons'
if (Test-Path $RfAddonsRoot) {
    # Prints "ISLEit <version>"
    $Version = ((& $ExeSrc --version | Out-String).Trim() -split ' ')[-1]
    if ($Version -notmatch '^\d+\.\d+\.\d+') { throw "Could not read the version of $ExeSrc." }
    $RfAddon = Join-Path $RfAddonsRoot "isleit\$Version"
    New-Item -ItemType Directory -Force -Path $RfAddon | Out-Null
    Copy-Item -Force $ExeSrc (Join-Path $RfAddon 'isleit.exe')
}

Start-Process -FilePath $ExeDst
Write-Host "ISLEit installed to $InstallDir and launched."
