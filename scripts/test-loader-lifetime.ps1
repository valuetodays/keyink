#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Dll,
    [Parameter(Mandatory)][ValidateSet('debug','release')][string]$Build
)
$ErrorActionPreference = 'Stop'
$timer = [Diagnostics.Stopwatch]::StartNew()
Write-Output "P03.07J build=$Build start=$([DateTimeOffset]::UtcNow.ToString('o'))"
$path = (Resolve-Path -LiteralPath $Dll).Path
$child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
[ProbeCheck]::RunLoading($env:KEYINK_LOADING_DLL, $env:KEYINK_LOADING_MODE)
[Console]::WriteLine("complete-$env:KEYINK_LOADING_MODE")
'@
try {
    foreach ($mode in 'stopped','switch','bind','detach','abort','recover') {
        $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
        $info.WorkingDirectory = $PSScriptRoot
        $info.UseShellExecute = $false
        $info.RedirectStandardInput = $true
        $info.RedirectStandardOutput = $true
        $info.Environment['KEYINK_LOADING_DLL'] = $path
        $info.Environment['KEYINK_LOADING_MODE'] = $mode
        foreach ($arg in '-STA','-NoProfile','-NonInteractive','-Command',$child) {
            $info.ArgumentList.Add($arg)
        }
        $proc = [Diagnostics.Process]::Start($info)
        try {
            $line = $proc.StandardOutput.ReadLineAsync()
            if (-not $line.Wait(45000)) {
                throw "Loading checkpoint timeout ($mode)"
            }
            if ($mode -eq 'abort') {
                if ($line.Result -cne 'worker-blocked' -or $proc.HasExited) {
                    throw 'Worker did not reach the termination checkpoint'
                }
                $proc.Kill()
                if (-not $proc.WaitForExit(10000) -or $proc.ExitCode -eq 0) {
                    throw 'Expected forced child exit'
                }
            } elseif ($line.Result -cne "complete-$mode" -or
                -not $proc.WaitForExit(10000) -or $proc.ExitCode -ne 0) {
                throw "Loading scenario failed ($mode)"
            }
            Write-Output "P03.07J build=$Build mode=$mode OK"
        } finally {
            if (-not $proc.HasExited) {
                $proc.Kill()
                $proc.WaitForExit()
            }
            $proc.Dispose()
        }
    }
} finally {
    $timer.Stop()
    Write-Output "P03.07J build=$Build end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds)"
}
