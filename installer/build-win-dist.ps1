param(
    # Defaults to the workspace version in Cargo.toml
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
if (-not $Version) {
    $Version = (Select-String -Path (Join-Path $Root 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
}
$Exe = Join-Path $Root 'target\release\isleit.exe'
if (-not (Test-Path $Exe)) {
    throw "Build release first: cargo build --release -p isleit"
}

$Dist = Join-Path $Root 'dist'
$Stage = Join-Path $Dist "ISLEit-$Version-win-x64"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path $Stage | Out-Null

Copy-Item -Force $Exe (Join-Path $Stage 'isleit.exe')
Copy-Item -Force (Join-Path $Root 'installer\install.ps1') (Join-Path $Stage 'install.ps1')
Copy-Item -Force (Join-Path $Root 'README.md') (Join-Path $Stage 'README.md')
Copy-Item -Force (Join-Path $Root 'LICENSE') (Join-Path $Stage 'LICENSE')
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'docs') | Out-Null
Copy-Item -Force (Join-Path $Root 'docs\INTEGRATION.md') (Join-Path $Stage 'docs\INTEGRATION.md')

$ZipPath = Join-Path $Dist "isleit-$Version-win-x64.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$Stage\*" -DestinationPath $ZipPath -CompressionLevel Optimal

$Hash = (Get-FileHash -Algorithm SHA256 $ZipPath).Hash.ToLower()
$Size = (Get-Item $ZipPath).Length
$HashLines = @("$Hash  isleit-$Version-win-x64.zip")

# Build Inno Setup .exe installer if ISCC is available
$Iscc = Get-Command iscc -ErrorAction SilentlyContinue
if ($Iscc) {
    & $Iscc.Source "-DMyAppVersion=$Version" (Join-Path $Root 'installer\isleit.iss')
    $SetupExe = Join-Path $Dist "ISLEit-Setup-$Version-x64.exe"
    if (Test-Path $SetupExe) {
        $ExeHash = (Get-FileHash -Algorithm SHA256 $SetupExe).Hash.ToLower()
        $HashLines += "$ExeHash  ISLEit-Setup-$Version-x64.exe"
    }
}
$HashLines | Set-Content -Encoding utf8 (Join-Path $Dist 'SHA256SUMS.txt')

Write-Output "DIST_ZIP=$ZipPath SIZE=$Size SHA256=$Hash"
