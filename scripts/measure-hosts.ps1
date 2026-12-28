#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Dll,
    [ValidateRange(1, 10)][int]$Rounds = 3,
    [ValidateRange(1, 4)][int]$Workers = 4
)
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$path = (Resolve-Path -LiteralPath $Dll).Path
Write-Host "HOSTS start=$([DateTimeOffset]::UtcNow.ToString('o')) rounds=$Rounds workers=$Workers"
function Start-TrialHost {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['KEYINK_TRIAL_DLL'] = $path
    $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
[ProbeCheck]::RunHosts($env:KEYINK_TRIAL_DLL)
'@
    foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
        $info.ArgumentList.Add($arg)
    }
    return [Diagnostics.Process]::Start($info)
}
try {
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    Write-Host "HOSTS cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) ram_mib=$([math]::Round($ram / 1MB))"
    foreach ($round in 1..$Rounds) {
        $children = @()
        try {
            foreach ($n in 1..$Workers) {
                $children += Start-TrialHost
            }
            foreach ($phase in 'before','one','four','done') {
                foreach ($proc in $children) {
                    $task = $proc.StandardOutput.ReadLineAsync()
                    if (-not $task.Wait(60000) -or $task.Result -cne $phase) {
                        throw "Host checkpoint failed ($round/$phase)"
                    }
                }
                if ($phase -eq 'done') {
                    break
                }
                for ($i = 0; $i -lt $Workers; $i++) {
                    $proc = $children[$i]
                    $proc.Refresh()
                    $commit = $proc.PrivateMemorySize64 / 1KB
                    $working = $proc.WorkingSet64 / 1KB
                    Write-Host "HOSTS $round $i $phase private=$commit working=$working"
                }
                foreach ($proc in $children) {
                    $proc.StandardInput.WriteLine('go')
                }
            }
            foreach ($proc in $children) {
                if (-not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
                    throw 'Host exit failed'
                }
            }
            Write-Host "HOSTS round=$round readback/survivor/unload OK"
        } finally {
            foreach ($proc in $children) {
                if (-not $proc.HasExited) {
                    $proc.Kill($true)
                    $proc.WaitForExit()
                }
                $proc.Dispose()
            }
        }
    }
} finally {
    $watch.Stop()
    Write-Host "HOSTS end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds)"
}
