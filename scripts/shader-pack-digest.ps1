<#
.SYNOPSIS
The digest the launcher checks the shader-replace folder against (launcher/src-tauri/src/pcsetup.rs).
.DESCRIPTION
SHA-256 over the files in the order of their names: name, a zero byte, the file's SHA-256.
#>
param([Parameter(Mandatory)][string]$Folder)

$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath $Folder).FullName
$files = @{}
foreach ($file in Get-ChildItem -LiteralPath $root -Recurse -File) {
    $files[$file.FullName.Substring($root.Length + 1).Replace('\', '/').ToLowerInvariant()] = $file.FullName
}
$names = [string[]]@($files.Keys)
[Array]::Sort($names, [StringComparer]::Ordinal)
$sha = [Security.Cryptography.SHA256]::Create()
$all = New-Object IO.MemoryStream
foreach ($name in $names) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($name)
    $all.Write($bytes, 0, $bytes.Length)
    $all.WriteByte(0)
    $hash = $sha.ComputeHash([IO.File]::ReadAllBytes($files[$name]))
    $all.Write($hash, 0, $hash.Length)
}
[BitConverter]::ToString($sha.ComputeHash($all.ToArray())).Replace('-', '').ToLowerInvariant()
