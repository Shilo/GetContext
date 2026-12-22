# Windows-only Phase 0 experiment. All mutations are confined to one fresh temp directory.
# Requires PowerShell 7 and Git for Windows. No parameters can nominate existing data.
#Requires -Version 7.0
[CmdletBinding()]
param([ValidateRange(0, 1500000)] [int] $SizeFiles = 16384)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This spike requires Windows and an NTFS temp volume.' }

$gitExe = (Get-Command git.exe -CommandType Application | Select-Object -First 1).Source
$temp = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($temp))
if ($drive.DriveFormat -ne 'NTFS') { throw 'The temp directory must be on NTFS.' }
$reparse = [IO.FileAttributes]::ReparsePoint
for ($parent = [IO.DirectoryInfo]::new($temp); $parent; $parent = $parent.Parent) {
    if (!$parent.Exists -or ($parent.Attributes -band $reparse)) {
        throw "Missing or reparse-point temp ancestor: $($parent.FullName)"
    }
}
$root = Join-Path $temp "getcontext-cleanup-$([guid]::NewGuid().ToString('N'))"
if (Test-Path -LiteralPath $root) { throw "Fixture path already exists: $root" }
New-Item -ItemType Directory -Path $root | Out-Null
$repo = Join-Path $root 'repo'
$hooks = Join-Path $root 'empty-hooks'

function Assert-True([bool] $Condition, [string] $Message) {
    if (!$Condition) { throw $Message }
}

function Assert-FixturePath([string] $Path, [switch] $AllowLeafReparse) {
    $absolute = [IO.Path]::GetFullPath($Path)
    if ($absolute -ne $root -and !$absolute.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) {
        throw "Path escapes the fresh fixture: $absolute"
    }
    $component = $absolute
    while ($true) {
        try {
            $attributes = [IO.File]::GetAttributes($component)
            if (($attributes -band $reparse) -and !($AllowLeafReparse -and $component -eq $absolute -and $component -ne $root)) {
                throw "Unexpected reparse point: $component"
            }
        } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] {}
        if ($component -eq $root) { break }
        $component = [IO.Path]::GetDirectoryName($component)
    }
}

function Remove-FixtureEntry([string] $Path) {
    Assert-FixturePath $Path -AllowLeafReparse
    $attributes = [IO.File]::GetAttributes($Path)
    if ($attributes -band [IO.FileAttributes]::Directory) {
        if (!($attributes -band $reparse)) {
            foreach ($child in [IO.Directory]::EnumerateFileSystemEntries($Path)) {
                Remove-FixtureEntry $child
            }
        }
        # A junction is removed as a leaf. Directory.Delete receives recurse=false.
        [IO.Directory]::Delete($Path, $false)
    } else {
        if (!($attributes -band $reparse) -and ($attributes -band [IO.FileAttributes]::ReadOnly)) {
            [IO.File]::SetAttributes($Path, $attributes -band (-bnot [IO.FileAttributes]::ReadOnly))
        }
        [IO.File]::Delete($Path)
    }
}

function Put-File([string] $Path, [string] $Content) {
    Assert-FixturePath $Path
    [IO.File]::WriteAllText($Path, $Content)
}

function Format-FixtureError([string] $Message) {
    $Message.Replace($root, '<fixture>').Replace($root.Replace('\', '/'), '<fixture>')
}

function Invoke-FixtureGit {
    param(
        [string] $At = $repo,
        [Parameter(Mandatory)] [string[]] $Arguments,
        [int[]] $Expected = @(0),
        [string] $InputText,
        [hashtable] $ExtraEnvironment = @{}
    )
    Assert-FixturePath $At
    $start = [Diagnostics.ProcessStartInfo]::new($gitExe)
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.RedirectStandardInput = $true
    foreach ($name in @($start.Environment.Keys)) {
        if ($name -match '^GIT_') { [void] $start.Environment.Remove($name) }
    }
    $start.Environment['HOME'] = $root
    $start.Environment['XDG_CONFIG_HOME'] = $root
    $start.Environment['GIT_CONFIG_NOSYSTEM'] = '1'
    $start.Environment['GIT_ATTR_NOSYSTEM'] = '1'
    $start.Environment['GIT_CONFIG_GLOBAL'] = Join-Path $root 'empty.gitconfig'
    $start.Environment['GIT_OPTIONAL_LOCKS'] = '0'
    $start.Environment['GIT_TERMINAL_PROMPT'] = '0'
    $start.Environment['LC_ALL'] = 'C'
    foreach ($name in $ExtraEnvironment.Keys) {
        Assert-FixturePath $ExtraEnvironment[$name]
        $start.Environment[$name] = $ExtraEnvironment[$name]
    }
    foreach ($arg in (@('-C', $At, '--no-optional-locks',
                '-c', 'gc.auto=0', '-c', 'maintenance.auto=false', '-c', 'core.fsmonitor=false',
                '-c', 'core.quotepath=off', '-c', "core.hooksPath=$hooks",
                '-c', 'core.autocrlf=false', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                '-c', 'commit.gpgSign=false') + $Arguments)) {
        $start.ArgumentList.Add($arg)
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if ($InputText) { $process.StandardInput.Write($InputText) }
        $process.StandardInput.Close()
        $process.WaitForExit()
        $result = [pscustomobject]@{
            Exit = $process.ExitCode
            Out = $stdout.GetAwaiter().GetResult()
            Error = $stderr.GetAwaiter().GetResult().Trim()
            Ms = $timer.ElapsedMilliseconds
        }
        if ($result.Exit -notin $Expected) {
            throw "git $($Arguments -join ' ') exited $($result.Exit): $($result.Error)"
        }
        $result
    } finally { $process.Dispose() }
}

function New-Worktree([string] $RelativePath, [string] $Branch, [string] $Start) {
    $path = Join-Path $root $RelativePath
    Assert-FixturePath $path
    if ($Branch) { $checkout = @('-b', $Branch) } else { $checkout = @('--detach') }
    $null = Invoke-FixtureGit -Arguments (@('worktree', 'add') + $checkout + @($path, $Start))
    $path
}

function Remove-TestWorktree([string] $Path, [int[]] $Expected = @(0)) {
    Assert-FixturePath $Path
    Invoke-FixtureGit -Arguments @('worktree', 'remove', '--', $Path) -Expected $Expected
}

function Get-Registration([string] $Path) {
    Assert-FixturePath $Path
    $normalized = $Path.Replace('\', '/')
    $listing = (Invoke-FixtureGit -Arguments @('worktree', 'list', '--porcelain')).Out.Trim()
    $listing -split '\r?\n\r?\n' | Where-Object { ($_ -split '\r?\n')[0] -ceq "worktree $normalized" }
}

function Get-Snapshot([string] $Path) {
    Assert-FixturePath $Path
    $registration = Get-Registration $Path
    Assert-True ([bool] $registration) "Missing registration for $Path"
    $gitFile = Join-Path $Path '.git'
    Assert-FixturePath $gitFile
    [pscustomobject]@{
        Registration = $registration
        Pointer = [IO.File]::ReadAllText($gitFile)
        Head = (Invoke-FixtureGit -At $Path -Arguments @('rev-parse', 'HEAD')).Out.Trim()
        Base = (Invoke-FixtureGit -Arguments @('rev-parse', 'refs/heads/main')).Out.Trim()
        Status = (Invoke-FixtureGit -At $Path -Arguments @(
                'status', '--porcelain=v1', '-z', '--untracked-files=all', '--ignored=traditional')).Out
    }
}

function Get-PatchId([string] $From, [string] $To) {
    $diff = Invoke-FixtureGit -Arguments @('diff', '--no-ext-diff', '--no-textconv', '--binary', $From, $To)
    $patch = Invoke-FixtureGit -Arguments @('patch-id', '--stable') -InputText $diff.Out
    [pscustomobject]@{ Id = ($patch.Out.Trim() -split ' ')[0]; Ms = $diff.Ms + $patch.Ms }
}

try {
    New-Item -ItemType Directory -Path $hooks | Out-Null
    Put-File (Join-Path $root 'empty.gitconfig') ''
    Write-Output "Windows $([Environment]::OSVersion.Version), PowerShell $($PSVersionTable.PSVersion), $((Invoke-FixtureGit -At $root -Arguments @('--version')).Out.Trim()), NTFS"
    $null = Invoke-FixtureGit -At $root -Arguments @('init', "--template=$hooks", '--initial-branch=main', $repo)
    Put-File (Join-Path $repo '.gitignore') "node_modules/`n/target/`n.env`n/held.bin`n/.claude/worktrees/`n"
    Put-File (Join-Path $repo 'tracked.txt') "base`n"
    $null = Invoke-FixtureGit -Arguments @('add', '.')
    $null = Invoke-FixtureGit -Arguments @('commit', '-m', 'Fixture base')
    $base = (Invoke-FixtureGit -Arguments @('rev-parse', 'HEAD')).Out.Trim()

    foreach ($unlinkFirst in @($false, $true)) {
        $suffix = if ($unlinkFirst) { 'unlinked' } else { 'raw' }
        $tree = New-Worktree "junction-$suffix" '' $base
        $target = Join-Path $root "sentinel-$suffix"
        Assert-FixturePath $target
        New-Item -ItemType Directory -Path $target | Out-Null
        $sentinel = Join-Path $target 'unique.txt'
        Put-File $sentinel 'fixture data outside the worktree'
        $link = Join-Path $tree 'node_modules'
        Assert-FixturePath $link
        $junction = New-Item -ItemType Junction -Path $link -Target $target
        Assert-True ($junction.LinkType -eq 'Junction') 'Expected an actual junction'
        Assert-True ([IO.Path]::GetFullPath($junction.Target) -eq $target) 'Unexpected junction target'
        if ($unlinkFirst) {
            Remove-FixtureEntry $link
            Assert-True (![IO.Directory]::Exists($link)) 'Junction unlink left a directory'
        }
        $removal = Remove-TestWorktree $tree @(0, 128, 255)
        $survived = [IO.File]::Exists($sentinel)
        if ($survived) {
            Assert-True ([IO.File]::ReadAllText($sentinel) -eq 'fixture data outside the worktree') 'Sentinel contents changed'
        }
        if ($unlinkFirst) {
            Assert-True ($survived -and $removal.Exit -eq 0 -and !(Get-Registration $tree) -and
                ![IO.Directory]::Exists($tree)) 'Safe unlink control failed'
        }
        $leftovers = if ([IO.Directory]::Exists($tree)) {
            ([IO.Directory]::EnumerateFileSystemEntries($tree) | Split-Path -Leaf | Sort-Object) -join ','
        } else { '(none)' }
        Write-Output "Junction ($suffix) gitExit=$($removal.Exit) sentinelSurvived=$survived folderExists=$([IO.Directory]::Exists($tree)) junctionExists=$([IO.Directory]::Exists($link)) registered=$([bool](Get-Registration $tree)) leftovers=$leftovers"
        if ($removal.Error) { Write-Output (Format-FixtureError $removal.Error) }
    }

    $tree = New-Worktree 'held-file' 'fixture/held' $base
    $heldPath = Join-Path $tree 'held.bin'
    Put-File $heldPath 'file held without delete sharing'
    $held = [IO.File]::Open($heldPath, 'Open', 'Read', 'ReadWrite')
    try {
        $removal = Remove-TestWorktree $tree @(0, 128, 255)
        Assert-True ([IO.File]::Exists($heldPath)) 'Fixture did not prevent deletion of the open file'
        $registered = [bool](Get-Registration $tree)
        $leftovers = ([IO.Directory]::EnumerateFileSystemEntries($tree) | Split-Path -Leaf | Sort-Object) -join ','
        Write-Output "Held file gitExit=$($removal.Exit) folderExists=$([IO.Directory]::Exists($tree)) registered=$registered leftovers=$leftovers"
        if ($removal.Error) { Write-Output (Format-FixtureError $removal.Error) }
    } finally { $held.Dispose() }

    $tree = New-Worktree 'squash' 'fixture/squash' $base
    foreach ($file in @('feature-one.txt', 'feature-two.txt')) {
        Put-File (Join-Path $tree $file) "$file`n"
        $null = Invoke-FixtureGit -At $tree -Arguments @('add', $file)
        $null = Invoke-FixtureGit -At $tree -Arguments @('commit', '-m', "Add $file")
    }
    $head = (Invoke-FixtureGit -At $tree -Arguments @('rev-parse', 'HEAD')).Out.Trim()
    $null = Invoke-FixtureGit -Arguments @('merge', '--squash', $head)
    $null = Invoke-FixtureGit -Arguments @('commit', '-m', 'Squashed feature')
    $main = (Invoke-FixtureGit -Arguments @('rev-parse', 'HEAD')).Out.Trim()
    $ancestry = Invoke-FixtureGit -Arguments @('merge-base', '--is-ancestor', $head, $main) -Expected @(1)
    $cherry = Invoke-FixtureGit -Arguments @('cherry', $main, $head)
    Assert-True (@($cherry.Out.Trim() -split '\r?\n' | Where-Object { $_.StartsWith('+ ') }).Count -eq 2) 'Expected cherry to miss a two-commit squash'
    $branchPatch = Get-PatchId $base $head
    $mainPatch = Get-PatchId $base $main
    Assert-True ($branchPatch.Id -and $branchPatch.Id -eq $mainPatch.Id) 'Expected equal aggregate and squash patch IDs'
    $mainTree = (Invoke-FixtureGit -Arguments @('rev-parse', "$main^{tree}")).Out.Trim()
    $objects = Join-Path $repo '.git/objects'
    $tempObjects = Join-Path $root 'merge-objects'
    New-Item -ItemType Directory -Path $tempObjects | Out-Null
    $odb = @{ GIT_OBJECT_DIRECTORY = $tempObjects; GIT_ALTERNATE_OBJECT_DIRECTORIES = $objects }
    $merge = Invoke-FixtureGit -Arguments @('merge-tree', '--write-tree', $main, $head) -ExtraEnvironment $odb
    Assert-True ($merge.Out.Trim() -eq $mainTree) 'Expected exact squash replay to leave main tree unchanged'
    Write-Output "Multi-commit squash isAncestor=$($ancestry.Exit -eq 0) ancestryMs=$($ancestry.Ms) cherryPlus=2 cherryMs=$($cherry.Ms) patchEqual=True patchMs=$($branchPatch.Ms + $mainPatch.Ms) replayMatchesMain=True replayMs=$($merge.Ms)"
    $null = Invoke-FixtureGit -Arguments @('revert', '--no-edit', $main)
    $reverted = (Invoke-FixtureGit -Arguments @('rev-parse', 'HEAD')).Out.Trim()
    $revertedTree = (Invoke-FixtureGit -Arguments @('rev-parse', 'HEAD^{tree}')).Out.Trim()
    $revertedPatch = Get-PatchId $base $reverted
    Assert-True (!$revertedPatch.Id) 'Expected the revert to cancel the net patch'
    $merge = Invoke-FixtureGit -Arguments @('merge-tree', '--write-tree', $reverted, $head) -ExtraEnvironment $odb
    Assert-True ($merge.Out.Trim() -ne $revertedTree) 'Historical patch match masked a revert'
    Put-File (Join-Path $repo 'main-only.txt') "different side of a clean replay`n"
    $null = Invoke-FixtureGit -Arguments @('add', 'main-only.txt')
    $null = Invoke-FixtureGit -Arguments @('commit', '-m', 'Independent main change')
    $objectCount = (Invoke-FixtureGit -Arguments @('count-objects', '-v')).Out
    $merge = Invoke-FixtureGit -Arguments @('merge-tree', '--write-tree', 'HEAD', $head) -ExtraEnvironment $odb
    $null = Invoke-FixtureGit -Arguments @('cat-file', '-e', "$($merge.Out.Trim())^{tree}") -Expected @(128)
    $null = Invoke-FixtureGit -Arguments @('cat-file', '-e', "$($merge.Out.Trim())^{tree}") -ExtraEnvironment $odb
    Assert-True ($objectCount -ceq (Invoke-FixtureGit -Arguments @('count-objects', '-v')).Out) 'Replay changed repo object counts'
    Write-Output 'Reverted squash historicalPatchEqual=True currentNetPatchEmpty=True replayMatchesCurrent=False newReplayTreeOnlyInTemporaryOdb=True'

    $tree = New-Worktree 'fake-home/.t3/worktrees/repo/t3-fixture-0001' 'fixture/lifecycle' $base
    $before = Get-Snapshot $tree
    Assert-True (!$before.Status) 'Expected a clean baseline'
    $null = Invoke-FixtureGit -Arguments @('merge-base', '--is-ancestor', $before.Head, $before.Base)
    Put-File (Join-Path $tree 'tracked.txt') 'dirty'
    Put-File (Join-Path $tree 'scratch.txt') 'untracked'
    Put-File (Join-Path $tree '.env') 'ignored and unique fixture content'
    $after = Get-Snapshot $tree
    foreach ($entry in @(' M tracked.txt', '?? scratch.txt', '!! .env')) {
        Assert-True ($entry -cin ($after.Status -split "`0")) "Expected status entry $entry"
    }
    Assert-True ($after.Head -eq $before.Head -and $before.Status -cne $after.Status) 'Status change should invalidate an unchanged HEAD'
    $dirty = Remove-TestWorktree $tree @(128, 255)
    $null = Invoke-FixtureGit -At $tree -Arguments @('restore', '--', 'tracked.txt')
    $untracked = Remove-TestWorktree $tree @(128, 255)
    Remove-FixtureEntry (Join-Path $tree 'scratch.txt')
    $ignored = Get-Snapshot $tree
    Assert-True ($ignored.Status.TrimEnd([char]0) -ceq '!! .env') 'Expected ignored-only status'
    $ignoredRemoval = Remove-TestWorktree $tree
    Assert-True (![IO.File]::Exists((Join-Path $tree '.env'))) 'Expected ignored file to disappear with the fixture checkout'
    Assert-True (!(Get-Registration $tree) -and ![IO.Directory]::Exists($tree)) 'Expected a stale path for the simulated session'
    $restored = New-Worktree 'fake-home/.t3/worktrees/repo/t3-fixture-0001' '' $before.Head
    $replacement = Get-Snapshot $restored
    Assert-True ($restored -eq $tree -and $replacement.Head -eq $before.Head -and
        $replacement.Registration -cne $before.Registration) 'Same path and HEAD should not hide a changed branch registration'
    Assert-True ([IO.File]::ReadAllText((Join-Path $restored 'tracked.txt')) -ceq "base`n" -and
        ![IO.File]::Exists((Join-Path $restored '.env'))) 'Expected restore to recover committed content only'
    $null = Invoke-FixtureGit -Arguments @('worktree', 'lock', '--reason', 'fixture owner busy', $restored)
    $locked = Get-Snapshot $restored
    Assert-True ($locked.Registration -match '(?m)^locked fixture owner busy\r?$') 'Expected lock to invalidate snapshot'
    $lockRemoval = Remove-TestWorktree $restored @(128, 255)
    Write-Output "Revalidation dirty/untracked/ignored detected at unchanged HEAD; dirtyRemoveExit=$($dirty.Exit) untrackedRemoveExit=$($untracked.Exit) ignoredOnlyRemoveExit=$($ignoredRemoval.Exit) samePathSameHeadReplacementDetected=True lockDetected=True lockRemoveExit=$($lockRemoval.Exit) committedRestore=True ignoredRestore=False"

    $claudeTree = New-Worktree 'repo/.claude/worktrees/fixture' 'worktree-fixture' $base
    $codexTree = New-Worktree 'fake-home/.codex/worktrees/abcd/repo' '' $base
    # Simulate a tool retaining a checkout path after an external Git operation.
    Write-Output 'Simulated T3 Code reference: original checkout missing, path now points to a detached replacement'
    $sessions = @(
        @{ Tool = 'Claude'; Path = $claudeTree },
        @{ Tool = 'Codex'; Path = $codexTree }
    )
    foreach ($session in $sessions) {
        Assert-True ([bool](Get-Registration $session.Path)) 'Expected a checkout for the simulated session'
        $null = Remove-TestWorktree $session.Path
        Assert-True (![IO.Directory]::Exists($session.Path) -and !(Get-Registration $session.Path)) 'Simulated session path still resolves'
        $stale = Invoke-FixtureGit -At $session.Path -Arguments @('rev-parse', 'HEAD') -Expected @(128)
        Write-Output "Simulated $($session.Tool) reference: path missing, registration missing, gitExit=$($stale.Exit)"
    }
    $staleTree = New-Worktree 'missing-checkout' '' $base
    Remove-FixtureEntry $staleTree
    Assert-True ((Get-Registration $staleTree) -match '(?m)^prunable ') 'Expected missing checkout to leave a prunable registration'
    Write-Output 'External folder deletion: path missing, prunable registration present'

    $tree = New-Worktree 'moved-refs' 'fixture/moved-refs' $base
    $before = Get-Snapshot $tree
    $null = Invoke-FixtureGit -At $tree -Arguments @('commit', '--allow-empty', '-m', 'Advance agent HEAD')
    $movedHead = Get-Snapshot $tree
    Assert-True ($movedHead.Status -ceq $before.Status -and $movedHead.Head -cne $before.Head) 'Missed clean HEAD change'
    $null = Invoke-FixtureGit -Arguments @('commit', '--allow-empty', '-m', 'Advance comparison ref')
    $movedBase = Get-Snapshot $tree
    Assert-True ($movedBase.Head -ceq $movedHead.Head -and $movedBase.Base -cne $movedHead.Base) 'Missed comparison ref change'
    $null = Invoke-FixtureGit -Arguments @('merge-base', '--is-ancestor', $movedBase.Head, $movedBase.Base) -Expected @(1)
    Write-Output 'Revalidation caught clean HEAD change and comparison ref change; updated HEAD is outside main ancestry'

    Add-Type -Path (Join-Path $PSScriptRoot 'FixtureSizing.cs')
    $sizeRoot = Join-Path $root 'sizing'
    $sizeTarget = Join-Path $root 'skip-target'
    Assert-FixturePath $sizeRoot
    Assert-FixturePath $sizeTarget
    New-Item -ItemType Directory -Path $sizeRoot, $sizeTarget | Out-Null
    Put-File (Join-Path $sizeTarget 'do-not-count.txt') 'sentinel outside sizing root'
    New-Item -ItemType Junction -Path (Join-Path $sizeRoot 'skip-me') -Target $sizeTarget | Out-Null
    $hardLinkSource = Join-Path $root 'shared.dat'
    Put-File $hardLinkSource 'hard-linked outside sizing root'
    New-Item -ItemType HardLink -Path (Join-Path $sizeRoot 'linked.dat') -Target $hardLinkSource | Out-Null
    $sparsePath = Join-Path $sizeRoot 'sparse.dat'
    Put-File $sparsePath ''
    $fsutilExe = Join-Path ([Environment]::SystemDirectory) 'fsutil.exe'
    & $fsutilExe sparse setflag $sparsePath | Out-Null
    Assert-True ($LASTEXITCODE -eq 0) 'Failed to mark fixture file sparse'
    $sparse = [IO.File]::OpenWrite($sparsePath)
    try {
        $sparse.SetLength(64MB)
        $block = [byte[]]::new(4096)
        $block[0] = 42
        $sparse.Write($block, 0, $block.Length)
        $sparse.Flush($true)
    } finally { $sparse.Dispose() }
    [FixtureSizing]::Populate($sizeRoot, $SizeFiles)
    $first = [FixtureSizing]::Measure($sizeRoot, $false)
    $second = [FixtureSizing]::Measure($sizeRoot, $false)
    $detailed = [FixtureSizing]::Measure($sizeRoot, $true)
    Assert-True ($first.Files -eq $SizeFiles + 2 -and $first.ReparsePoints -eq 1) 'Sizing traversed the junction or missed a file'
    Assert-True ($detailed.Files -eq $first.Files -and $detailed.Bytes -eq $first.Bytes) 'Metadata and handle totals disagree'
    Assert-True ($detailed.SharedFiles -eq 1 -and $detailed.SharedBytes -eq [IO.FileInfo]::new($hardLinkSource).Length) 'Expected hard-link count of two for one file'
    Assert-True ($detailed.SparseAllocation -gt 0 -and $detailed.SparseAllocation -lt 64MB) 'Expected sparse allocation below logical length'
    Write-Output "Sizing files=$($first.Files) skippedReparsePoints=$($first.ReparsePoints) logicalBytes=$($first.Bytes) linkedFiles=$($detailed.SharedFiles) linkedLogicalBytes=$($detailed.SharedBytes) allocationBytes=$($detailed.Allocation) exclusiveAllocationBytes=$($detailed.ExclusiveAllocation) sparseAllocationBytes=$($detailed.SparseAllocation) firstPassMs=$($first.Ms) repeatPassMs=$($second.Ms) perHandlePassMs=$($detailed.Ms)"
} finally {
    if ([IO.Directory]::Exists($root)) { Remove-FixtureEntry $root }
}
