#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$begin = [DateTimeOffset]::UtcNow
$timer = [System.Diagnostics.Stopwatch]::StartNew()
$exitCode = 1
Write-Output "probe-start=$($begin.ToString('o'))"
try {
    if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString() -ne 'X64') {
        throw 'Requires Windows x64 PowerShell.'
    }
    $dll = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../target/debug/keyink_tsf_probe.dll')).Path
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class ProbeCheck {
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int CanUnload();
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetClass(ref Guid clsid, ref Guid iid, IntPtr output);

    public static void Run(string path) {
        IntPtr module = NativeLibrary.Load(path);
        try {
            var unload = Marshal.GetDelegateForFunctionPointer<CanUnload>(
                NativeLibrary.GetExport(module, "DllCanUnloadNow"));
            var getClass = Marshal.GetDelegateForFunctionPointer<GetClass>(
                NativeLibrary.GetExport(module, "DllGetClassObject"));
            Guid clsid = Guid.Empty;
            Guid iid = new Guid("00000001-0000-0000-C000-000000000046");
            if (unload() != 0) {
                throw new InvalidOperationException("Expected idle server");
            }
            IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
            try {
                Marshal.WriteIntPtr(output, new IntPtr(1));
                int hr = getClass(ref clsid, ref iid, output);
                if (hr != unchecked((int)0x80040111) || Marshal.ReadIntPtr(output) != IntPtr.Zero) {
                    throw new InvalidOperationException("Unknown class must clear output");
                }
            } finally {
                Marshal.FreeHGlobal(output);
            }
            if (getClass(ref clsid, ref iid, IntPtr.Zero) != unchecked((int)0x80004003)) {
                throw new InvalidOperationException("Expected E_POINTER");
            }
            if (unload() != 0) {
                throw new InvalidOperationException("Request leaked a reference");
            }
        } finally {
            NativeLibrary.Free(module);
        }
    }
}
'@
    foreach ($cycle in 1..3) {
        [ProbeCheck]::Run($dll)
        Write-Output "probe-cycle=$cycle load/exports/unknown-class/null-output/free OK"
    }
    $exitCode = 0
}
finally {
    $timer.Stop()
    Write-Output "probe-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) exit=$exitCode"
}
