param(
    [Parameter(Mandatory)][ValidateSet('Memory', 'Drain', 'Host')][string]$Mode,
    [Parameter(Mandatory)][string]$ProfilePath,
    [int]$AppId
)

$ErrorActionPreference = 'Stop'

function Test-ProfileProcess($Process) {
    $Process.Name -eq 'msedgewebview2.exe' -and $Process.CommandLine -and
        $Process.CommandLine.IndexOf($ProfilePath.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase) -ge 0
}

if ($Mode -eq 'Drain') {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $total = [Diagnostics.Stopwatch]::StartNew()
    $orphaned = 0
    while (($left = @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
        Where-Object { Test-ProfileProcess $_ })).Count) {
        if ($timer.Elapsed.TotalSeconds -ge 25) {
            # WebView2 158 can keep its debug-port browser alive after the killed host exits.
            # End once, and only processes whose command line names this disposable fixture profile.
            if ($orphaned) { throw 'The fixture WebView2 profile did not drain' }
            $orphaned = $left.Count
            $left | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
            $timer.Restart()
        }
        Start-Sleep -Milliseconds 200
    }
    @{ elapsedMs = $total.ElapsedMilliseconds; orphaned = $orphaned } | ConvertTo-Json -Compress
    return
}

if ($Mode -eq 'Host') {
    $os = Get-CimInstance Win32_OperatingSystem
    @{
        windows = "$($os.Caption) $($os.Version)"
        lastBoot = $os.LastBootUpTime.ToString('o')
        cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
        installedMemoryBytes = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    } | ConvertTo-Json -Compress
    return
}

$processes = @(Get-CimInstance Win32_Process)
$family = [Collections.Generic.HashSet[uint32]]::new()
[void]$family.Add($AppId)
do {
    $before = $family.Count
    foreach ($process in $processes) {
        if ($family.Contains($process.ParentProcessId)) { [void]$family.Add($process.ProcessId) }
    }
} while ($before -ne $family.Count)

$targets = @($processes | Where-Object {
    $_.ProcessId -eq $AppId -or ($_.Name -eq 'msedgewebview2.exe' -and
        ($family.Contains($_.ProcessId) -or (Test-ProfileProcess $_)))
})
if ($AppId -notin $targets.ProcessId -or -not ($targets.CommandLine -match '--type=renderer')) {
    throw 'The app and its WebView2 renderer must both be present'
}

$counters = @{}
$filter = ($targets | ForEach-Object { "IDProcess = $($_.ProcessId)" }) -join ' OR '
Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter $filter | ForEach-Object {
    $counters[$_.IDProcess] = $_
}
$breakdown = @(foreach ($process in $targets) {
    $counter = $counters[$process.ProcessId]
    if ($null -eq $counter.WorkingSetPrivate) {
        throw "No private working-set counter for PID $($process.ProcessId)"
    }
    $role = if ($process.ProcessId -eq $AppId) { 'app' }
        elseif ($process.CommandLine -match '--type=([^\s"]+)') { $Matches[1] }
        else { 'browser' }
    @{
        pid = $process.ProcessId
        role = $role
        privateWorkingSetBytes = [long]$counter.WorkingSetPrivate
        workingSetBytes = [long]$counter.WorkingSet
    }
})
@{
    privateWorkingSetBytes = [long]($breakdown.privateWorkingSetBytes | Measure-Object -Sum).Sum
    workingSetBytes = [long]($breakdown.workingSetBytes | Measure-Object -Sum).Sum
    processes = $breakdown
} | ConvertTo-Json -Depth 4 -Compress
