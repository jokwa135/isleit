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
if (Test-Path (Join-Path $Root 'THIRD_PARTY_NOTICES.md')) {
    Copy-Item -Force (Join-Path $Root 'THIRD_PARTY_NOTICES.md') (Join-Path $Stage 'THIRD_PARTY_NOTICES.md')
}
New-Item -ItemType Directory -Force -Path (Join-Path $Stage 'docs') | Out-Null
Copy-Item -Force (Join-Path $Root 'docs\INTEGRATION.md') (Join-Path $Stage 'docs\INTEGRATION.md')

$ZipPath = Join-Path $Dist "isleit-$Version-win-x64.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$Stage\*" -DestinationPath $ZipPath -CompressionLevel Optimal

$Hash = (Get-FileHash -Algorithm SHA256 $ZipPath).Hash.ToLower()
$Size = (Get-Item $ZipPath).Length
$HashLines = @("$Hash  isleit-$Version-win-x64.zip")

# Locate Inno Setup compiler (PATH first, then local tool installs)
$IsccPath = $null
$IsccCmd = Get-Command iscc -ErrorAction SilentlyContinue
if ($IsccCmd) {
    $IsccPath = $IsccCmd.Source
} else {
    $Candidates = @(
        'D:\AI\Tools\InnoSetup6\ISCC.exe',
        'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
        'C:\Program Files\Inno Setup 6\ISCC.exe'
    )
    foreach ($Cand in $Candidates) {
        if (Test-Path $Cand) {
            $IsccPath = $Cand
            break
        }
    }
}

$SetupExe = $null
if ($IsccPath) {
    & $IsccPath "-DMyAppVersion=$Version" (Join-Path $Root 'installer\isleit.iss')
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }
    $CandidateExe = Join-Path $Dist "ISLEit-Setup-$Version-x64.exe"
    if (Test-Path $CandidateExe) {
        $SetupExe = $CandidateExe
        $ExeHash = (Get-FileHash -Algorithm SHA256 $SetupExe).Hash.ToLower()
        $HashLines += "$ExeHash  ISLEit-Setup-$Version-x64.exe"
    }
}
$HashLines | Set-Content -Encoding utf8 (Join-Path $Dist 'SHA256SUMS.txt')

Write-Output "DIST_ZIP=$ZipPath SIZE=$Size SHA256=$Hash"
if ($SetupExe) {
    $ExeSize = (Get-Item $SetupExe).Length
    Write-Output "DIST_EXE=$SetupExe SIZE=$ExeSize"
}
