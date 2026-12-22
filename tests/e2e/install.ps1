#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Installer,
    [switch]$InstallOnly
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The NSIS smoke requires Windows' }
$setup = Get-Item -LiteralPath $Installer
$config = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../../src-tauri/tauri.conf.json') -Raw |
    ConvertFrom-Json
if ($config.bundle.windows.nsis.installMode -ne 'currentUser') { throw 'Expected the per-user NSIS package' }
$product = $config.productName
$identifier = $config.identifier
$publisher = $config.bundle.publisher ?? ($identifier.Split('.')[1] ?? $identifier)
# Both Tauri executables have the same product/version metadata. NSIS's
# first-header signature distinguishes the installer from the app itself.
$nsisHeader = [Text.Encoding]::Latin1.GetString([byte[]](0xef, 0xbe, 0xad, 0xde)) + 'NullsoftInst'
if ($setup.Extension -ne '.exe' -or $setup.VersionInfo.ProductName -ne $product -or
    $setup.VersionInfo.ProductVersion -ne $config.version -or
    -not [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($setup.FullName)).Contains($nsisHeader)) {
    throw 'Supply the NSIS installer built from this checkout'
}
$binaryName = 'getcontext'
$uninstallRegistry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$publisherRegistry = "Software\$publisher"
$locationRegistry = "$publisherRegistry\$product"
$runRegistry = 'Software\Microsoft\Windows\CurrentVersion\Run'
$runtimeRegistry = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'

$cu = 'CurrentUser'
$hives = $cu, 'LocalMachine'
$views = 'Registry64', 'Registry32'
$mutex = [Threading.Mutex]::new($false, "Local\$identifier.installer-smoke")

function Read-Registry($Hive, $View, $Key, $Value) {
    $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($Hive, $View)
    try {
        $entry = $base.OpenSubKey($Key)
        if ($null -ne $entry) {
            try { $entry.GetValue($Value) } finally { $entry.Dispose() }
        }
    } finally {
        $base.Dispose()
    }
}

function Find-Registration {
    foreach ($hive in $hives) {
        foreach ($view in $views) {
            $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, $view)
            try {
                $items = $base.OpenSubKey($uninstallRegistry)
                if ($null -eq $items) { continue }
                try {
                    foreach ($name in $items.GetSubKeyNames()) {
                        $item = $items.OpenSubKey($name)
                        if ($null -eq $item) { continue }
                        try {
                            if ($name -eq $product -or $item.GetValue('DisplayName') -eq $product) {
                                [pscustomobject]@{
                                    Hive = $hive
                                    Directory = ([string]$item.GetValue('InstallLocation')).Trim('"')
                                    Version = $item.GetValue('DisplayVersion')
                                }
                            }
                        } finally { $item.Dispose() }
                    }
                } finally { $items.Dispose() }
            } finally { $base.Dispose() }
        }
    }
}

function Invoke-Nsis($File, $Arguments) {
    $info = [Diagnostics.ProcessStartInfo]::new($File)
    $info.Arguments = $Arguments
    $info.WorkingDirectory = $runRoot
    $process = [Diagnostics.Process]::Start($info)
    try {
        if (-not $process.WaitForExit(120000)) {
            $process.Kill($true)
            throw "NSIS process timed out: $File"
        }
        if ($process.ExitCode -ne 0) { throw "NSIS process exited with code $($process.ExitCode): $File" }
    } finally {
        $process.Dispose()
    }
}

# Leaves the app open, so the uninstaller has to close it.
function Start-InstalledApp($File, $StateFile, $WebViewFolder) {
    $info = [Diagnostics.ProcessStartInfo]::new($File)
    $info.WorkingDirectory = $runRoot
    foreach ($key in @($info.Environment.Keys)) {
        if ($key -match '^(WEBVIEW2_|GETCONTEXT_TEST_)') { [void]$info.Environment.Remove($key) }
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($info)
    $ready = $false
    try {
        do {
            if ($process.HasExited -or $timer.Elapsed.TotalSeconds -ge 30) { throw 'The installed app did not open' }
            $process.Refresh()
            $ready = $process.MainWindowHandle -ne 0 -and (Test-Path -LiteralPath $StateFile -PathType Leaf) -and
                (Test-Path -LiteralPath $WebViewFolder -PathType Container)
            if (-not $ready) { Start-Sleep -Milliseconds 100 }
        } until ($ready)
        $timer.ElapsedMilliseconds
    } finally {
        if (-not $ready -and -not $process.HasExited) {
            $process.Kill($true)
            [void]$process.WaitForExit(5000)
        }
        $process.Dispose()
    }
}

function Clear-TestInstallLocation($Directory, $PublisherExisted) {
    foreach ($view in $views) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($cu, $view)
        try {
            $key = $base.OpenSubKey($locationRegistry)
            if ($null -ne $key) {
                try {
                    if ($key.GetValue('') -ne $Directory) { throw 'Unexpected installer registry location during cleanup' }
                } finally { $key.Dispose() }
                $base.DeleteSubKey($locationRegistry)
            }
            $parent = $base.OpenSubKey($publisherRegistry)
            if ($null -ne $parent) {
                try { $empty = $parent.SubKeyCount -eq 0 -and $parent.ValueCount -eq 0 }
                finally { $parent.Dispose() }
                if ($empty -and -not $PublisherExisted[$view]) { $base.DeleteSubKey($publisherRegistry) }
            }
        } finally {
            $base.Dispose()
        }
    }
}

$locked = $false
$runRoot = $null
try {
    $locked = $mutex.WaitOne(0)
    if (-not $locked) { throw 'An installer smoke is already running for this product' }
    if (@(Find-Registration).Count) {
        throw 'The product is already registered. Use a clean Windows account or VM for this smoke.'
    }
    if (-not $InstallOnly -and (Get-Process -Name $binaryName -ErrorAction SilentlyContinue)) {
        throw 'A product instance is running. Close it before testing a fresh installed app launch.'
    }
    $publisherExisted = @{}
    $runtime = $false
    foreach ($hive in $hives) {
        foreach ($view in $views) {
            $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, $view)
            try {
                $key = $base.OpenSubKey($locationRegistry)
                if ($null -ne $key) {
                    $key.Dispose()
                    throw 'A previous product installer location exists. Use a clean Windows account or VM.'
                }
                if ($hive -eq $cu) {
                    $key = $base.OpenSubKey($publisherRegistry)
                    $publisherExisted[$view] = $null -ne $key
                    if ($key) { $key.Dispose() }
                }
            } finally { $base.Dispose() }
            $version = Read-Registry $hive $view $runtimeRegistry 'pv'
            if ($version -and $version -ne '0.0.0.0') { $runtime = $true }
            if ($null -ne (Read-Registry $hive $view $runRegistry $product)) { throw 'A product autostart entry already exists' }
        }
    }
    if (-not $runtime) { throw 'Preinstall WebView2 Runtime to keep the NSIS smoke limited to this product' }
    $roamingData = Join-Path ([Environment]::GetFolderPath('ApplicationData')) $identifier
    $localData = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) $identifier
    # The debug app leaves both folders behind empty.
    if (-not $InstallOnly -and (Get-ChildItem -LiteralPath $roamingData, $localData -Force -ErrorAction SilentlyContinue)) {
        throw 'The installed app needs a fresh Windows profile. Use -InstallOnly for installer checks without an app launch.'
    }
    $runRoot = [IO.Directory]::CreateTempSubdirectory('getcontext-install-').FullName
    $destination = Join-Path $runRoot 'Installed App'
    $uninstaller = Join-Path $destination 'uninstall.exe'
    $installedExe = Join-Path $destination "$binaryName.exe"
    try {
        # NSIS requires /D= to be last and unquoted even when the value contains spaces.
        Invoke-Nsis $setup.FullName "/S /NS /D=$destination"
        $registration = @(Find-Registration)
        if (-not $registration.Count -or @($registration | Where-Object {
            $_.Hive -ne $cu -or $_.Directory -ne $destination -or $_.Version -ne $config.version
        }).Count) { throw 'Expected the matching version registered only in HKCU under the temp install directory' }
        $installed = Get-Item -LiteralPath $installedExe
        $installedSha256 = (Get-FileHash -LiteralPath $installed.FullName -Algorithm SHA256).Hash
        $windowReadyMs = if (-not $InstallOnly) {
            Start-InstalledApp $installedExe (Join-Path $roamingData 'state.db') (Join-Path $localData 'EBWebView')
        }
    } finally {
        if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
            if (@(Find-Registration | Where-Object { $_.Hive -ne $cu -or $_.Directory -ne $destination }).Count) {
                throw 'An unexpected registration appeared. The smoke will preserve its files and registry.'
            }
            $flags = if ($InstallOnly) { '/S' } else { '/S /DELETEAPPDATA' }
            # _?= keeps this a directly awaited process instead of an NSIS temp clone.
            Invoke-Nsis $uninstaller "$flags _?=$destination"
        }
        if (@(Find-Registration).Count) { throw 'The uninstall entry remains after cleanup' }
        Clear-TestInstallLocation $destination $publisherExisted
        if ((Test-Path -LiteralPath $installedExe) -or (-not $InstallOnly -and (
            (Test-Path -LiteralPath $roamingData) -or (Test-Path -LiteralPath $localData)
        ))) { throw 'The uninstaller left application files or test state' }
    }
    @{
        installer = @{
            bytes = $setup.Length
            sha256 = (Get-FileHash -LiteralPath $setup.FullName -Algorithm SHA256).Hash
        }
        sizeBudgetBytes = 10000000
        installedBinarySha256 = $installedSha256
        installedWindowReadyMs = $windowReadyMs
        uninstallVerified = $true
    } | ConvertTo-Json
    if ($setup.Length -gt 10000000) { throw 'The installer exceeds the 10 MB budget' }
} finally {
    try {
        if ($runRoot) {
            $item = Get-Item -LiteralPath $runRoot
            $parent = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))
            if ($item.Parent.FullName -ne $parent -or $item.Name -notlike 'getcontext-install-*' -or $item.LinkType) {
                throw 'Installer cleanup destination is outside the generated temp root'
            }
            if (-not @(Find-Registration).Count) {
                Remove-Item -LiteralPath $item.FullName -Recurse -Force
            } else {
                Write-Warning "Preserved the temporary directory for recovery: $runRoot"
            }
        }
    } finally {
        if ($locked) { $mutex.ReleaseMutex() }
        $mutex.Dispose()
    }
}
