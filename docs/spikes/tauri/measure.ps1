#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Executable,
    [string]$Installer,
    [ValidateRange(1, 50)][int]$Pairs = 5,
    [string]$OutputFile = './tauri-baseline-results.json'
)

$ErrorActionPreference = 'Stop'
$exePath = (Resolve-Path -LiteralPath $Executable).Path
$runRoot = Join-Path ([IO.Path]::GetTempPath()) ("getcontext-tauri-measure-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $runRoot | Out-Null

function Get-ProfileProcesses([string]$profile) {
    Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
        Where-Object { $_.CommandLine -and $_.CommandLine.Contains($profile, [StringComparison]::OrdinalIgnoreCase) }
}

function Get-MemorySample([int]$appId, [string]$profile, [long]$readyMs) {
    $processes = @(Get-CimInstance Win32_Process)
    $family = [Collections.Generic.HashSet[uint32]]::new()
    [void]$family.Add($appId)
    do {
        $previousCount = $family.Count
        foreach ($process in $processes) {
            if ($family.Contains($process.ParentProcessId)) {
                [void]$family.Add($process.ProcessId)
            }
        }
    } while ($family.Count -ne $previousCount)

    # A WebView2 process can still be attributed via its unique profile if it
    # outlives its immediate parent. Union these sets by PID in one snapshot.
    $targets = $processes | Where-Object {
        $_.ProcessId -eq $appId -or (
            $_.Name -eq 'msedgewebview2.exe' -and (
                $family.Contains($_.ProcessId) -or (
                    $_.CommandLine -and $_.CommandLine.Contains($profile, [StringComparison]::OrdinalIgnoreCase)
                )
            )
        )
    }
    $counters = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter (
        ($targets | ForEach-Object { "IDProcess = $($_.ProcessId)" }) -join ' OR '
    ) | ForEach-Object { $counters[[uint32]$_.IDProcess] = $_ }

    $breakdown = @(foreach ($process in $targets) {
        $counter = $counters[$process.ProcessId]
        if ($null -eq $counter -or $null -eq $counter.WorkingSetPrivate) {
            throw "No private working-set counter for PID $($process.ProcessId)"
        }
        $role = 'app'
        if ($process.ProcessId -ne $appId) {
            $role = 'browser'
            if ($process.CommandLine -match '--type=([^\s"]+)') {
                $role = $Matches[1]
                if ($process.CommandLine -match '--utility-sub-type=([^\s"]+)') {
                    $role += "/$($Matches[1])"
                }
            }
        }
        [ordered]@{
            pid = $process.ProcessId
            parentPid = $process.ParentProcessId
            role = $role
            version = (Get-Item -LiteralPath $process.ExecutablePath).VersionInfo.ProductVersion
            privateWorkingSetBytes = $counter.WorkingSetPrivate
        }
    })
    if ($breakdown.Count -lt 2 -or 'renderer' -notin $breakdown.role) {
        throw 'The app and its WebView2 renderer were not both observed.'
    }
    [ordered]@{
        millisecondsSinceReady = $readyMs
        totalBytes = [long]($breakdown.privateWorkingSetBytes | Measure-Object -Sum).Sum
        processes = $breakdown
    }
}

function Invoke-Sample([string]$profile, [string]$label, [bool]$measureMemory) {
    $marker = Join-Path $runRoot "$label.ready"
    $info = [Diagnostics.ProcessStartInfo]::new($exePath)
    $info.Environment['GETCONTEXT_SPIKE_PROFILE'] = $profile
    $info.Environment['GETCONTEXT_SPIKE_READY'] = $marker
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $app = [Diagnostics.Process]::Start($info)
    try {
        while (-not [IO.File]::Exists($marker)) {
            if ($app.HasExited -or $timer.Elapsed.TotalSeconds -ge 30) {
                throw "Readiness marker missing after $($timer.ElapsedMilliseconds) ms in $label"
            }
            Start-Sleep -Milliseconds 5
        }
        $startupMs = [Math]::Round($timer.Elapsed.TotalMilliseconds, 1)
        $memory = @()
        if ($measureMemory) {
            $idleTimer = [Diagnostics.Stopwatch]::StartNew()
            $memory = @(10, 15, 20 | ForEach-Object {
                $delay = ($_ * 1000) - $idleTimer.ElapsedMilliseconds
                if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }
                Get-MemorySample $app.Id $profile $idleTimer.ElapsedMilliseconds
            })
        }
        $result = [ordered]@{
            run = $label
            startupMs = $startupMs
            idleMemory = $memory
        }
    } finally {
        if (-not $app.HasExited) {
            $app.Refresh()
            [void]$app.CloseMainWindow()
            if (-not $app.WaitForExit(5000)) {
                $app.Kill()
                [void]$app.WaitForExit(5000)
            }
        }
        $exitCode = $app.ExitCode
        $app.Dispose()
        $drain = [Diagnostics.Stopwatch]::StartNew()
        while (@(Get-ProfileProcesses $profile).Count -gt 0) {
            if ($drain.Elapsed.TotalSeconds -ge 75) {
                throw "WebView2 did not exit for $label; the next launch would not start a new process tree."
            }
            Start-Sleep -Milliseconds 250
        }
    }
    if ($exitCode -ne 0) { throw "App exited with code $exitCode in $label" }
    $result.profileDrainMs = $drain.ElapsedMilliseconds
    Write-Host "$label ready in $startupMs ms; profile processes exited after $($result.profileDrainMs) ms"
    $result
}

$timestamp = [DateTimeOffset]::Now.ToString('o')
$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$installerArtifact = $null
if ($Installer) {
    $file = Get-Item -LiteralPath $Installer
    $installerArtifact = [ordered]@{
        bytes = $file.Length
        sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    }
}
$runs = @(for ($i = 1; $i -le $Pairs; $i++) {
    $profile = Join-Path $runRoot "pair-$i-profile"
    Invoke-Sample $profile "cold-profile-$i" $false
    Invoke-Sample $profile "warm-profile-$i" ($i -eq $Pairs)
})
$codeProcesses = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name = 'Code' OR Name LIKE 'Code#%'")
$report = [ordered]@{
    timestamp = $timestamp
    windows = "$($os.Caption) $($os.Version)"
    lastBoot = $os.LastBootUpTime.ToString('o')
    cpu = $cpu.Name
    installedMemoryBytes = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    executableBytes = (Get-Item -LiteralPath $exePath).Length
    executableSha256 = (Get-FileHash -LiteralPath $exePath -Algorithm SHA256).Hash
    installer = $installerArtifact
    vscodeSnapshot = [ordered]@{
        processes = $codeProcesses.Count
        privateWorkingSetBytes = [long]($codeProcesses.WorkingSetPrivate | Measure-Object -Sum).Sum
    }
    runs = $runs
}
$report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $OutputFile
Write-Host "Report: $OutputFile"
Write-Host "Disposable profiles: $runRoot"
