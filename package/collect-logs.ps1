# Puts the logs, vannum.ini, the settings and a few facts about this PC in
# vannum-logs.zip on the desktop. Your Windows user name is taken out first.
# Nothing is sent anywhere.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$desktop = [Environment]::GetFolderPath('Desktop')
if (-not $desktop) { $desktop = $here }
$zip = Join-Path $desktop 'vannum-logs.zip'
$temp = Join-Path ([IO.Path]::GetTempPath()) ('vannum-logs-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null

function Copy-Clean($from, $name) {
    # Line by line: a long evening's log can be hundreds of MB. The game may still have it open.
    $in = New-Object IO.StreamReader((New-Object IO.FileStream($from, 'Open', 'Read', 'ReadWrite')))
    $out = New-Object IO.StreamWriter((Join-Path $temp $name))
    try {
        while ($null -ne ($line = $in.ReadLine())) {
            if ($line.IndexOf('Users', [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $line = $line -replace '(?i)(Users[\\/]+)[^\\/"'']+', '$1you'
            }
            $out.WriteLine($line)
        }
    } finally { $in.Dispose(); $out.Dispose() }
}

try {
    $found = 0
    $counts = @()
    $logs = Join-Path $here 'logs'
    if (Test-Path -LiteralPath $logs) {
        foreach ($log in Get-ChildItem -LiteralPath $logs -Filter 'vannum-*.log') { Copy-Clean $log.FullName $log.Name; $found++ }
        # The F12 test's pictures, one per turn.
        $pictures = Join-Path $logs 'test-pictures'
        if (Test-Path -LiteralPath $pictures) {
            $to = Join-Path $temp 'test-pictures'
            New-Item -ItemType Directory -Path $to -Force | Out-Null
            Get-ChildItem -LiteralPath $pictures -Filter '*.png' | Copy-Item -Destination $to
        }
        # What a profile build ran (scripts/PGO.md), as it is: binary, and no paths in it. Dated, as
        # each zip carries different counts under the same file name.
        $counts = @(Get-ChildItem -LiteralPath $logs -Filter '*.profraw' -File)
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        foreach ($file in $counts) {
            try { Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $temp "profile-$stamp-$($file.Name)") }
            catch { throw "Close the game, then run this again: $($file.Name) is in use." }
        }
    }
    # The LarpCity run of MEASURE-LARPCITY.cmd, to compare with.
    $said = Join-Path $here 'larpcity-folder.txt'
    if (Test-Path -LiteralPath $said) {
        $other = (Get-Content -LiteralPath $said -TotalCount 1).Trim()
        if ($other) {
            $play = Join-Path $other 'logs\play.log'
            if (Test-Path -LiteralPath $play) { Copy-Clean $play 'larpcity-play.log'; $found++ }
        }
    }
    foreach ($name in 'vannum.ini', 'vannum-choices.ini', 'launcher-config.json') {
        $file = Join-Path $here $name
        if (Test-Path -LiteralPath $file) { Copy-Clean $file $name }
    }
    $data = Join-Path $here 'data'
    if (Test-Path -LiteralPath $data) {
        $n = 0
        foreach ($file in Get-ChildItem -LiteralPath $data -Recurse -Depth 3 -File -Filter 'settings.ini') {
            $n++
            Copy-Clean $file.FullName "settings-$n.ini"
        }
    }
    $facts = @("Collected $(Get-Date -Format s)", "Logs: $found")
    if ($counts) { $facts += "Profile counts: $($counts.Count), $([math]::Round(($counts | Measure-Object Length -Sum).Sum / 1MB)) MB" }
    try {
        $os = Get-CimInstance Win32_OperatingSystem
        $facts += "Windows: $($os.Caption) $($os.BuildNumber)"
        $facts += "RAM: $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB, commit limit $([math]::Round($os.TotalVirtualMemorySize / 1MB, 1)) GB"
        $facts += Get-CimInstance Win32_Processor | ForEach-Object { "CPU: $($_.Name.Trim())" }
        $facts += Get-CimInstance Win32_VideoController | ForEach-Object { "GPU: $($_.Name), driver $($_.DriverVersion), $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution) at $($_.CurrentRefreshRate) Hz" }
        # The slot the card sits in: the lane count and speed of every link up to the processor.
        $device = (Get-PnpDevice -Class Display -PresentOnly -ErrorAction SilentlyContinue | Select-Object -First 1).InstanceId
        for ($i = 0; $device -like 'PCI*' -and $i -lt 5; $i++) {
            $value = { param($key) (Get-PnpDeviceProperty -InstanceId $device -KeyName $key -ErrorAction SilentlyContinue).Data }
            $facts += "PCIe link $i`: x$(& $value 'DEVPKEY_PciDevice_CurrentLinkWidth') gen $(& $value 'DEVPKEY_PciDevice_CurrentLinkSpeed') now, x$(& $value 'DEVPKEY_PciDevice_MaxLinkWidth') gen $(& $value 'DEVPKEY_PciDevice_MaxLinkSpeed') at most"
            $device = & $value 'DEVPKEY_Device_Parent'
        }
        $facts += Get-CimInstance Win32_PageFileUsage | ForEach-Object { "Page file: $($_.AllocatedBaseSize) MB" }
        # 0.5.11: more of the PC in one go.
        $facts += Get-CimInstance Win32_Processor | ForEach-Object { "CPU cores: $($_.NumberOfCores), threads $($_.NumberOfLogicalProcessors), max $($_.MaxClockSpeed) MHz" }
        $sticks = @(Get-CimInstance Win32_PhysicalMemory)
        if ($sticks) { $facts += "RAM sticks: $($sticks.Count) x $([math]::Round($sticks[0].Capacity / 1GB)) GB at $($sticks[0].ConfiguredClockSpeed) MT/s" }
        $managed = (Get-CimInstance Win32_ComputerSystem).AutomaticManagedPagefile
        $facts += "Page file system managed: $managed"
        $video = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
        Get-ChildItem -LiteralPath $video -ErrorAction SilentlyContinue | ForEach-Object {
            $q = (Get-ItemProperty -LiteralPath $_.PSPath -Name 'HardwareInformation.qwMemorySize' -ErrorAction SilentlyContinue).'HardwareInformation.qwMemorySize'
            if ($q) { $facts += "Video memory: $([math]::Round([double]$q / 1GB, 1)) GB ($((Get-ItemProperty -LiteralPath $_.PSPath).DriverDesc))" }
        }
        $hags = (Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name HwSchMode -ErrorAction SilentlyContinue).HwSchMode
        $facts += "Hardware-accelerated GPU scheduling: $(if ($hags -eq 2) { 'on' } elseif ($hags -eq 1) { 'off' } else { 'not set' })"
        $gameMode = (Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\GameBar' -Name AutoGameModeEnabled -ErrorAction SilentlyContinue).AutoGameModeEnabled
        $facts += "Game Mode: $(if ($gameMode -eq 0) { 'off' } else { 'on' })"
        foreach ($disk in Get-PhysicalDisk -ErrorAction SilentlyContinue) { $facts += "Disk: $($disk.FriendlyName), $($disk.MediaType), $($disk.BusType), $([math]::Round($disk.Size / 1GB)) GB" }
        foreach ($volume in Get-Volume -ErrorAction SilentlyContinue | Where-Object { $_.DriveLetter }) { $facts += "Drive $($volume.DriveLetter): $([math]::Round($volume.SizeRemaining / 1GB)) GB free of $([math]::Round($volume.Size / 1GB))" }
        $facts += "Vannum folder on drive: $((Split-Path -Qualifier $here))"
        $cache = Join-Path $here 'cache'
        if (Test-Path -LiteralPath $cache) {
            foreach ($dir in Get-ChildItem -LiteralPath $cache -Directory) {
                $bytes = (Get-ChildItem -LiteralPath $dir.FullName -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
                $facts += "Cache $($dir.Name): $([math]::Round($bytes / 1MB)) MB"
            }
        }
        $backups = Join-Path $here 'save-backups'
        if (Test-Path -LiteralPath $backups) { $facts += "Save backups: $(@(Get-ChildItem -LiteralPath $backups -Directory).Count)" }
    } catch { $facts += "PC facts not available: $_" }
    Set-Content -LiteralPath (Join-Path $temp 'pc.txt') -Value $facts -Encoding UTF8

    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    Compress-Archive -Path (Join-Path $temp '*') -DestinationPath $zip
    if ($counts) {
        # In the zip now: set aside, so the next zip has only the counts that come after.
        $sent = Join-Path $logs 'profile-sent'
        New-Item -ItemType Directory -Path $sent -Force | Out-Null
        foreach ($file in $counts) {
            try { Move-Item -LiteralPath $file.FullName -Destination (Join-Path $sent "profile-$stamp-$($file.Name)") }
            catch { Write-Host "$($file.Name) stays in logs: $_" }
        }
        $mb = [math]::Round((Get-Item -LiteralPath $zip).Length / 1MB)
        Write-Host "The profile build's counts are in the zip ($mb MB)."
        if ($mb -gt 30) { Write-Host "WARNING: vannum-logs.zip is $mb MB, maybe too big for the chat. If it will not upload, say so there." }
    }
    # The launcher's "Collect logs" button reads this line.
    Write-Output "ZIP=$zip"
    if ($found) { Write-Host "Done: vannum-logs.zip is on your desktop. Put it in the chat." }
    else { Write-Host "No game logs yet. Play first, then run this again." }
} finally { Remove-Item -LiteralPath $temp -Recurse -Force }
