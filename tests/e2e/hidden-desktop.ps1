# Runs one program on its own Windows desktop, so its windows, dialogs and
# focus never reach the person using this PC. Ends with the program's exit code.
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Folder, [string]$Arguments = '')
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class HiddenDesktop {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo {
        public int cb; public string reserved; public string desktop; public string title;
        public int x, y, width, height, columns, rows, fill, flags;
        public short show, reserved2; public IntPtr reserved3, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInfo { public IntPtr process, thread; public int processId, threadId; }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcess(string program, string command, IntPtr process, IntPtr thread, bool inherit,
        uint flags, IntPtr environment, string folder, ref StartupInfo startup, out ProcessInfo info);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out int code);

    public static int Run(string program, string arguments, string folder) {
        const uint AllAccess = 0x10000000;
        string name = "GetContextTest" + System.Diagnostics.Process.GetCurrentProcess().Id;
        IntPtr desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, AllAccess, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception();
        try {
            StartupInfo startup = new StartupInfo();
            startup.cb = Marshal.SizeOf(typeof(StartupInfo));
            startup.desktop = name;
            ProcessInfo info;
            if (!CreateProcess(program, "\"" + program + "\" " + arguments, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, folder, ref startup, out info)) throw new Win32Exception();
            WaitForSingleObject(info.process, 0xFFFFFFFF);
            int code;
            GetExitCodeProcess(info.process, out code);
            return code;
        } finally { CloseDesktop(desktop); }
    }
}
'@
exit [HiddenDesktop]::Run($Program, $Arguments, $Folder)
