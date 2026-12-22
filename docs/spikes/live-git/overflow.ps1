param([ValidateRange(500, 25000)][int]$Files = 5000)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This probe requires PowerShell 7 on Windows.' }

Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Threading;

public static class GetContextOverflowProbe {
    public static int[] Run(string root, int files) {
        int notifications = 0;
        int overflows = 0;
        using var blocked = new ManualResetEventSlim();
        using var release = new ManualResetEventSlim();
        using var overflow = new ManualResetEventSlim();
        using var watcher = new FileSystemWatcher(root) {
            InternalBufferSize = 4096,
            NotifyFilter = NotifyFilters.FileName,
        };
        watcher.Created += (_, eventArgs) => {
            if (Interlocked.Increment(ref notifications) == 1) {
                blocked.Set();
                release.Wait(TimeSpan.FromSeconds(20));
            }
        };
        watcher.Error += (_, eventArgs) => {
            if (eventArgs.GetException() is InternalBufferOverflowException) {
                Interlocked.Increment(ref overflows);
                overflow.Set();
            }
        };
        watcher.EnableRaisingEvents = true;
        File.WriteAllText(Path.Combine(root, "block-first-callback"), "");
        if (!blocked.Wait(TimeSpan.FromSeconds(5))) {
            throw new IOException("The first file notification never reached the watcher.");
        }
        try {
            for (int i = 0; i < files; i++) {
                var name = i.ToString("D5") + new string('x', 120);
                File.WriteAllText(Path.Combine(root, name), "");
            }
        } finally {
            release.Set();
        }
        overflow.Wait(TimeSpan.FromSeconds(3));
        watcher.EnableRaisingEvents = false;
        return new[] { notifications, overflows };
    }
}
'@

$probeParent = (Resolve-Path -LiteralPath ([System.IO.Path]::GetTempPath())).ProviderPath.TrimEnd('\', '/')
$probeFolder = [System.IO.Directory]::CreateTempSubdirectory('getcontext-overflow-').FullName
try {
    $counts = [GetContextOverflowProbe]::Run($probeFolder, $Files)
    @{
        bufferBytes = 4096
        filesCreated = (Get-ChildItem -LiteralPath $probeFolder -File).Count
        notifications = $counts[0]
        overflows = $counts[1]
    } | ConvertTo-Json -Compress
} finally {
    $probeResolved = (Resolve-Path -LiteralPath $probeFolder).ProviderPath
    if ((Split-Path -Parent $probeResolved) -ne $probeParent -or
        (Split-Path -Leaf $probeResolved) -notlike 'getcontext-overflow-*') {
        throw "Unexpected probe directory before cleanup. $probeResolved"
    }
    Remove-Item -LiteralPath $probeResolved -Recurse -Force
}
