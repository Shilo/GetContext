param(
    [Parameter(Mandatory)][int]$AppProcessId,
    [Parameter(Mandatory)][string]$Executable,
    [ValidateSet('Read', 'Restore', 'Narrow', 'ResetSize')][string]$Action = 'Read'
)

$ErrorActionPreference = 'Stop'
$app = Get-Process -Id $AppProcessId
if ($app.Path -ne (Resolve-Path -LiteralPath $Executable).Path) {
    throw 'The acceptance app executable does not match.'
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class GetContextWindowState {
    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    private delegate bool EnumWindowsCallback(IntPtr window, IntPtr data);

    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsCallback callback, IntPtr data);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr window, StringBuilder name, int length);
    [DllImport("user32.dll", ExactSpelling = true)] private static extern bool PostMessageW(IntPtr window, uint message, UIntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr order, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);

    public static IntPtr FindAppWindow(uint processId) {
        // MainWindowHandle can point to Tao's event window while the app is minimized.
        IntPtr match = IntPtr.Zero;
        bool unique = EnumWindows((window, data) => {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner != processId) return true;

            var name = new StringBuilder(256);
            if (GetClassName(window, name, name.Capacity) == 0 || name.ToString() != "Tauri Window") return true;
            if (match != IntPtr.Zero) return false;
            match = window;
            return true;
        }, IntPtr.Zero);
        return unique ? match : IntPtr.Zero;
    }

    public static bool Restore(IntPtr window) {
        const uint WM_SYSCOMMAND = 0x0112;
        const uint SC_RESTORE = 0xF120;
        return PostMessageW(window, WM_SYSCOMMAND, new UIntPtr(SC_RESTORE), IntPtr.Zero);
    }
}
'@

$handle = [GetContextWindowState]::FindAppWindow($AppProcessId)
if ($handle -eq [IntPtr]::Zero) {
    throw 'Could not find a unique Tauri window for the acceptance app.'
}
if ($Action -eq 'Restore') {
    if (-not [GetContextWindowState]::Restore($handle)) {
        throw 'Could not restore the acceptance window.'
    }
} elseif ($Action -in 'Narrow', 'ResetSize') {
    $scale = [GetContextWindowState]::GetDpiForWindow($handle) / 96.0
    $width, $height = if ($Action -eq 'Narrow') { 520, 720 } else { 1200, 800 }
    if (-not [GetContextWindowState]::SetWindowPos($handle, [IntPtr]::Zero, 0, 0, [int]($width * $scale), [int]($height * $scale), 0x16)) {
        throw 'Could not resize the acceptance window.'
    }
}

$bounds = New-Object GetContextWindowState+Rect
$clientOrigin = New-Object GetContextWindowState+Point
if (-not [GetContextWindowState]::GetWindowRect($handle, [ref]$bounds) -or
    -not [GetContextWindowState]::ClientToScreen($handle, [ref]$clientOrigin)) {
    throw 'Could not measure the acceptance window.'
}

@{
    minimized = [GetContextWindowState]::IsIconic($handle)
    maximized = [GetContextWindowState]::IsZoomed($handle)
    topInset = $clientOrigin.Y - $bounds.Top
} | ConvertTo-Json -Compress
