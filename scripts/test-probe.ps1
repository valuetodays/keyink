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
    $exitCode = 0
}
finally {
    $timer.Stop()
    Write-Output "probe-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) exit=$exitCode"
}
