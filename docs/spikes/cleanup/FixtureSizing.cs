using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

// A single-threaded benchmark for the disposable fixture.
public static class FixtureSizing
{
    [StructLayout(LayoutKind.Sequential)]
    private struct FileStandardInfo
    {
        public long AllocationSize;
        public long EndOfFile;
        public uint NumberOfLinks;
        public byte DeletePending;
        public byte Directory;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern SafeFileHandle CreateFileW(
        string path, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetFileInformationByHandleEx(
        SafeFileHandle file, int infoClass, out FileStandardInfo info, uint size);

    public sealed class Result
    {
        public long Files, Bytes, SharedFiles, SharedBytes, Allocation, ExclusiveAllocation, SparseAllocation;
        public long ReparsePoints, Ms;
    }

    public static void Populate(string root, int count)
    {
        const int filesPerDirectory = 256;
        for (int start = 0; start < count; start += filesPerDirectory)
        {
            string dir = Directory.CreateDirectory(Path.Combine(root, $"batch-{start / filesPerDirectory}")).FullName;
            for (int index = start; index < Math.Min(count, start + filesPerDirectory); index++)
                File.WriteAllBytes(Path.Combine(dir, $"{index}.dat"), Array.Empty<byte>());
        }
    }

    public static Result Measure(string root, bool allocation)
    {
        var result = new Result();
        var timer = Stopwatch.StartNew();
        Walk(new DirectoryInfo(root), result, allocation);
        result.Ms = timer.ElapsedMilliseconds;
        return result;
    }

    private static void Walk(DirectoryInfo directory, Result result, bool allocation)
    {
        foreach (var entry in directory.EnumerateFileSystemInfos())
        {
            if ((entry.Attributes & FileAttributes.ReparsePoint) != 0)
            {
                result.ReparsePoints++;
                continue;
            }
            if (entry is DirectoryInfo child)
            {
                Walk(child, result, allocation);
                continue;
            }
            var file = (FileInfo)entry;
            result.Files++;
            result.Bytes += file.Length;
            if (!allocation) continue;

            const uint readAttributes = 0x80, shareAll = 7, openExisting = 3, openReparsePoint = 0x00200000;
            const int standardInfo = 1;
            using var handle = CreateFileW(file.FullName, readAttributes, shareAll, IntPtr.Zero,
                openExisting, openReparsePoint, IntPtr.Zero);
            if (handle.IsInvalid || !GetFileInformationByHandleEx(handle, standardInfo,
                out var info, (uint)Marshal.SizeOf<FileStandardInfo>()))
                throw new Win32Exception(Marshal.GetLastWin32Error(), file.FullName);
            if (info.EndOfFile != file.Length || info.Directory != 0 || info.DeletePending != 0)
                throw new IOException($"Fixture file changed during measurement: {file.FullName}");
            result.Allocation += info.AllocationSize;
            if (info.NumberOfLinks > 1)
            {
                result.SharedFiles++;
                result.SharedBytes += file.Length;
            }
            else
            {
                result.ExclusiveAllocation += info.AllocationSize;
            }
            if ((file.Attributes & FileAttributes.SparseFile) != 0)
                result.SparseAllocation += info.AllocationSize;
        }
    }
}
