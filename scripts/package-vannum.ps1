<#
.SYNOPSIS
Builds Larp-Vannum and packs Vannum-Setup.exe and larp-vannum-win64.zip in dist.
.DESCRIPTION
Runs upstream's own release script for the build and its checks, then adds
this fork's preset, first-run settings and Americas Launcher support.
.PARAMETER SkipBuild
Packs the builds already made from this commit.
.PARAMETER PgoProfdata
A merged profile of the tester's play to optimise vodka.exe for (scripts/PGO.md).
.PARAMETER ProfileGenerate
An instrumented vodka.exe that counts what it runs, to make that profile (scripts/PGO.md).
#>
[CmdletBinding()]
param([switch]$SkipBuild, [string]$PgoProfdata, [switch]$ProfileGenerate)

$ErrorActionPreference = 'Stop'
$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$version = (Get-Content -Raw -LiteralPath (Join-Path $repo 'VANNUM_VERSION')).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "VANNUM_VERSION must be X.Y.Z, not '$version'." }

# Passed on only when given: build-release.ps1 refuses them beside -SkipBuild.
$pgo = @{}
if ($PgoProfdata) { $pgo.PgoProfdata = $PgoProfdata }
if ($ProfileGenerate) { $pgo.ProfileGenerate = $true }
& (Join-Path $PSScriptRoot 'build-release.ps1') -SkipInstaller -SkipBuild:$SkipBuild @pgo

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
Copy-Item -Path (Join-Path $repo 'package\*') -Destination $stage -Exclude 'RELEASE-NOTES.md'
# The launcher checks the shader files against this: we compile them ourselves, so VODKA's own digest never fits.
$digest = & (Join-Path $PSScriptRoot 'shader-pack-digest.ps1') (Join-Path $stage 'shader-replace')
Set-Content -LiteralPath (Join-Path $stage 'shader-pack.sha256') -Value $digest -Encoding ASCII
# Portable: both programs keep saves, settings and cache here when these exist.
Set-Content -LiteralPath (Join-Path $stage 'vodka-portable.txt') -Value 'Keeps the launcher settings in this folder.' -Encoding ASCII
foreach ($folder in 'data', 'cache') {
    New-Item -ItemType Directory -Path (Join-Path $stage $folder) | Out-Null
    Set-Content -LiteralPath (Join-Path $stage "$folder\keep.txt") -Value 'Keep this folder.' -Encoding ASCII
}

# The installer. It removes exactly the files it brought, so list them, deepest folders last.
$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe' }
if (-not (Test-Path -LiteralPath $makensis)) { throw 'NSIS is needed for the installer: choco install nsis' }
$list = Join-Path $dist 'vannum-uninstall.nsh'
$own = { param($item) $item.FullName.Substring($stage.Length + 1) }
$lines = @(Get-ChildItem -LiteralPath $stage -Recurse -File -Force | ForEach-Object { & $own $_ } |
    Where-Object { $_ -notmatch '^(data|cache)\\' } | ForEach-Object { 'Delete "$INSTDIR\' + $_ + '"' })
$lines += @(Get-ChildItem -LiteralPath $stage -Recurse -Directory -Force | ForEach-Object { & $own $_ } |
    Where-Object { $_ -notmatch '^(data|cache)(\\|$)' } | Sort-Object Length -Descending | ForEach-Object { 'RMDir "$INSTDIR\' + $_ + '"' })
Set-Content -LiteralPath $list -Value $lines -Encoding UTF8
$setup = Join-Path $dist 'Vannum-Setup.exe'
$icon = Join-Path $repo 'launcher\src-tauri\icons\icon.ico'
& $makensis /V2 "/DVERSION=$version" "/DPAYLOAD=$stage" "/DICON=$icon" "/DOUTFILE=$setup" "/DUNINSTALL_FILES=$list" (Join-Path $PSScriptRoot 'vannum-setup.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis ended with $LASTEXITCODE" }
Remove-Item -LiteralPath $list

# The names of vodka.exe's addresses (LARP_CPU_SAMPLES, scripts/cpu_samples.py): the link map and
# the PDB of this very build, a release asset of their own so the download stays as it was.
$built = Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo 'target' }) 'x86_64-pc-windows-msvc\release'
$map = Join-Path $built 'vodka.map'
if (-not (Test-Path -LiteralPath $map)) { throw "No link map at $map (apps/larp/build.rs links vodka.exe with /MAP)." }
$exeBytes = [IO.File]::ReadAllBytes((Join-Path $stage 'vodka.exe'))
$stamp = '{0:x8}' -f [BitConverter]::ToUInt32($exeBytes, [BitConverter]::ToInt32($exeBytes, 0x3c) + 8)
$mapStamp = (Select-String -LiteralPath $map -Pattern '^\s*Timestamp is ([0-9a-f]{8})' | Select-Object -First 1).Matches.Groups[1].Value
if ($mapStamp -ne $stamp) { Write-Warning "The link map's timestamp ($mapStamp) is not the packed vodka.exe's ($stamp): an old map?" }
$symbolFiles = @($map)
$pdb = Join-Path $built 'vodka.pdb'
if (Test-Path -LiteralPath $pdb) { $symbolFiles += $pdb } else { Write-Warning "No vodka.pdb at ${pdb}: vodka-symbols.zip holds the map only." }
$symbols = Join-Path $dist 'vodka-symbols.zip'
if (Test-Path -LiteralPath $symbols) { Remove-Item -LiteralPath $symbols -Force }
Compress-Archive -LiteralPath $symbolFiles -DestinationPath $symbols
Write-Host "Packed $symbols ($([math]::Round((Get-Item $symbols).Length / 1MB, 1)) MB, vodka.exe timestamp $stamp)"

$zip = Join-Path $dist 'larp-vannum-win64.zip'
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -LiteralPath $stage -DestinationPath $zip
$sums = foreach ($file in $setup, $zip) {
    "$((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant())  $(Split-Path -Leaf $file)"
}
Set-Content -LiteralPath (Join-Path $dist 'larp-vannum-SHA256.txt') -Value $sums -Encoding ASCII
foreach ($file in $setup, $zip) { Write-Host "Packed $file ($([math]::Round((Get-Item $file).Length / 1MB, 1)) MB)" }
