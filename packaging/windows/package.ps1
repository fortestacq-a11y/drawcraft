<#
.SYNOPSIS
  Build and package DrawCraft for Windows (.msi + portable .zip).
#>
param(
  [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
  [switch] $SkipBuild
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

$Version = $env:DRAWCRAFT_VERSION
if (-not $Version) {
  $inPkg = $false
  foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
    if ($line -match '^\s*\[') { $inPkg = ($line.Trim() -eq '[workspace.package]'); continue }
    if ($inPkg -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
  }
}
if (-not $Version) { throw 'could not read [workspace.package] version from Cargo.toml' }
$MsiVersion = ($Version -split '-')[0]

$Target = switch ($Arch) {
  'x64'   { 'x86_64-pc-windows-msvc' }
  'arm64' { 'aarch64-pc-windows-msvc' }
}
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

if (-not $SkipBuild) {
  $flagVar = 'CARGO_TARGET_' + ($Target.ToUpper() -replace '-', '_') + '_RUSTFLAGS'
  [Environment]::SetEnvironmentVariable($flagVar, '-C target-feature=+crt-static')
  Invoke-Native "cargo build ($Target)" {
    Push-Location $Root
    try {
      cargo build --release --target $Target -p drawcraft-app -p drawcraft-cli
    } finally {
      Pop-Location
    }
  }
}

$BinDir = Join-Path $TargetDir "$Target\release"
$Work = Join-Path $TargetDir "windows-package-$Arch"
$Stage = Join-Path $Work 'stage'
Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Stage | Out-Null

Copy-Item (Join-Path $BinDir 'drawcraft.exe') $Stage
Copy-Item (Join-Path $BinDir 'drawcraft-cli.exe') $Stage
foreach ($doc in 'LICENSE', 'README.md', 'THIRD_PARTY_NOTICES', 'ATTRIBUTION.md') {
  Copy-Item (Join-Path $Root $doc) $Stage
}

# Build a single-entry PNG-wrapped ICO from app_icon_256.png (supported by Windows Vista+ & WiX).
$PngBytes = [System.IO.File]::ReadAllBytes((Join-Path $Root 'crates\drawcraft-app\assets\app_icon_256.png'))
$IconPath = Join-Path $Work 'drawcraft.ico'
$IcoStream = [System.IO.File]::Create($IconPath)
$Bw = New-Object System.IO.BinaryWriter($IcoStream)
try {
  $Bw.Write([UInt16]0)   # Reserved
  $Bw.Write([UInt16]1)   # Type 1 = ICO
  $Bw.Write([UInt16]1)   # Image count
  $Bw.Write([Byte]0)     # Width 256 -> 0
  $Bw.Write([Byte]0)     # Height 256 -> 0
  $Bw.Write([Byte]0)     # Palette
  $Bw.Write([Byte]0)     # Reserved
  $Bw.Write([UInt16]1)   # Planes
  $Bw.Write([UInt16]32)  # BPP
  $Bw.Write([UInt32]$PngBytes.Length)
  $Bw.Write([UInt32]22)  # Offset after 6 + 16 bytes header
  $Bw.Write($PngBytes)
} finally {
  $Bw.Dispose()
  $IcoStream.Dispose()
}

$Msi = Join-Path $Dist "drawcraft-$Version-windows-$Arch.msi"
Invoke-Native 'wix build' {
  wix build (Join-Path $PSScriptRoot 'drawcraft.wxs') `
    -arch $Arch `
    -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext `
    -d "Version=$MsiVersion" `
    -d "StageDir=$Stage" `
    -d "IconPath=$IconPath" `
    -o $Msi
}
Remove-Item -Force -ErrorAction SilentlyContinue ([IO.Path]::ChangeExtension($Msi, '.wixpdb'))

$Zip = Join-Path $Dist "drawcraft-$Version-windows-$Arch-portable.zip"
Remove-Item -Force $Zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $Zip

Get-Item $Msi, $Zip | Format-Table Name, Length
