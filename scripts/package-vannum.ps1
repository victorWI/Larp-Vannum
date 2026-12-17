<#
.SYNOPSIS
Builds Larp-Vannum and packs larp-vannum-win64.zip in dist.
.DESCRIPTION
Runs upstream's own release script for the build and its checks, then adds
this fork's preset, first-run settings and Americas Launcher support.
.PARAMETER SkipBuild
Packs the builds already made from this commit.
#>
[CmdletBinding()]
param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$version = (Get-Content -Raw -LiteralPath (Join-Path $repo 'VANNUM_VERSION')).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "VANNUM_VERSION must be X.Y.Z, not '$version'." }

& (Join-Path $PSScriptRoot 'build-release.ps1') -SkipInstaller -SkipBuild:$SkipBuild

$dist = Join-Path $repo 'dist'
$base = Join-Path $dist 'vodka-win64'
$name = "Larp-Vannum-$version"
$stage = Join-Path $dist $name
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -Path (Join-Path $base '*') -Destination $stage -Recurse
Rename-Item -LiteralPath (Join-Path $stage 'vodka-launcher.exe') -NewName 'vannum-launcher.exe'
# Americas Launcher looks for victory.exe when a custom runner uses a copy you already have.
Copy-Item -LiteralPath (Join-Path $stage 'vodka.exe') -Destination (Join-Path $stage 'victory.exe')
Copy-Item -Path (Join-Path $repo 'package\*') -Destination $stage
# Portable: both programs keep saves, settings and cache here when these exist.
Set-Content -LiteralPath (Join-Path $stage 'vodka-portable.txt') -Value 'Keeps the launcher settings in this folder.' -Encoding ASCII
foreach ($folder in 'data', 'cache') {
    New-Item -ItemType Directory -Path (Join-Path $stage $folder) | Out-Null
    Set-Content -LiteralPath (Join-Path $stage "$folder\keep.txt") -Value 'Keep this folder.' -Encoding ASCII
}

$zip = Join-Path $dist 'larp-vannum-win64.zip'
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -LiteralPath $stage -DestinationPath $zip
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
Set-Content -LiteralPath (Join-Path $dist 'larp-vannum-SHA256.txt') -Value "$hash  larp-vannum-win64.zip" -Encoding ASCII
Write-Host "Packed $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)"
