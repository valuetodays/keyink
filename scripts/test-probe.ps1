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
    Add-Type -Path (Join-Path $PSScriptRoot 'ProbeCheck.cs')
    foreach ($cycle in 1..3) {
        [ProbeCheck]::Run($dll)
        Write-Output "probe-cycle=$cycle exports/factory/identity/create/refcount/locks/errors/tsf-activation/free OK"
    }
    $service = [Guid]'3b9a748e-539a-48be-81aa-2d5ee707f520'
    foreach ($profile in 'debug', 'release') {
        $file = Join-Path $PSScriptRoot "../target/$profile/keyink_tsf.dll"
        foreach ($cycle in 1..3) {
            [ProbeCheck]::Run((Resolve-Path -LiteralPath $file).Path, $service)
            Write-Output "P03.04B1 profile=$profile cycle=$cycle lifecycle/pass-through/retry OK"
        }
    }
    # Only the short-lived child exits at the checkpoint. Never terminate an
    # existing host. The second process must load the same DLL from scratch.
    foreach ($profile in 'debug', 'release') {
        foreach ($mode in 'pending', 'fresh') {
            $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
            $info.UseShellExecute = $false
            $info.WorkingDirectory = $PSScriptRoot
            $info.RedirectStandardOutput = $true
            $info.Environment['KEYINK_TEST_PROFILE'] = $profile
            $info.Environment['KEYINK_TEST_MODE'] = $mode
            $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
$dll = (Resolve-Path -LiteralPath "../target/$env:KEYINK_TEST_PROFILE/keyink_tsf.dll").Path
if ($env:KEYINK_TEST_MODE -eq 'pending') {
    [ProbeCheck]::PendingCheckpoint = [Action]{
        [Console]::WriteLine('pending-visible')
        [Console]::Out.Flush()
        [Environment]::Exit(0)
    }
}
[ProbeCheck]::Run($dll, [Guid]'3b9a748e-539a-48be-81aa-2d5ee707f520')
[Console]::WriteLine('fresh-unloaded')
'@
            foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
                $info.ArgumentList.Add($arg)
            }
            $proc = [Diagnostics.Process]::Start($info)
            try {
                $output = $proc.StandardOutput.ReadToEndAsync()
                if (-not $proc.WaitForExit(60000)) {
                    $proc.Kill($true)
                    throw "Child host timed out ($profile/$mode)"
                }
                $lines = $output.GetAwaiter().GetResult().Trim() -split '\r?\n'
                $expected = if ($mode -eq 'pending') { 'pending-visible' } else { 'fresh-unloaded' }
                if ($proc.ExitCode -ne 0 -or $lines[-1] -ne $expected) {
                    throw "Child host checkpoint failed ($profile/$mode)"
                }
                Write-Output "P03.06B profile=$profile mode=$mode checkpoint=$expected OK"
            } finally {
                $proc.Dispose()
            }
        }
    }
    $exitCode = 0
}
finally {
    $timer.Stop()
    Write-Output "probe-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) exit=$exitCode"
}
