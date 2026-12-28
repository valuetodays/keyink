#Requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateRange(1, 300)][int]$IdleSeconds = 10
)
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$frequency = [Diagnostics.Stopwatch]::Frequency
$root = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$folder = Join-Path $root 'KeyInk'
$staged = Join-Path $root 'new.json'
$current = Join-Path $folder 'settings.json'
$children = @()
$ok = $false
$retries = @{ 5 = 0; 32 = 0; 33 = 0; total = 0; writes = 0 }
Write-Host "P04.06 start=$([DateTimeOffset]::UtcNow.ToString('o')) idle_s=$IdleSeconds expected_minutes=2-4"

function Start-ReloadHost {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['LOCALAPPDATA'] = $root
    $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
[ProbeCheck]::RunReloadBench((Join-Path $env:LOCALAPPDATA 'keyink_tsf.dll'))
'@
    foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
        $info.ArgumentList.Add($arg)
    }
    return [Diagnostics.Process]::Start($info)
}

function Receive-ReloadLine($proc, [string]$pattern) {
    $task = $proc.StandardOutput.ReadLineAsync()
    if (-not $task.Wait(60000) -or $null -eq $task.Result -or $task.Result -cnotmatch $pattern) {
        throw "Unexpected reload checkpoint at $pattern"
    }
    return $task.Result
}

function Send-ReloadCommand([string]$command) {
    foreach ($proc in $children) {
        $proc.StandardInput.WriteLine($command)
    }
}

function Confirm-ReloadPhase([string]$stage) {
    foreach ($proc in $children) {
        $null = Receive-ReloadLine $proc "^$stage$"
    }
}

function Get-ReloadResources($proc) {
    $proc.Refresh()
    return @{
        Cpu = $proc.TotalProcessorTime.TotalMilliseconds
        Private = [long]($proc.PrivateMemorySize64 / 1KB)
        Working = [long]($proc.WorkingSet64 / 1KB)
        Handles = $proc.HandleCount
        Threads = $proc.Threads.Count
    }
}

function Measure-ReloadIdle([string]$stage) {
    Start-Sleep -Milliseconds 500
    $before = @($children | ForEach-Object { Get-ReloadResources $_ })
    $start = $clock.Elapsed.TotalMilliseconds
    Start-Sleep -Seconds $IdleSeconds
    $duration = $clock.Elapsed.TotalMilliseconds - $start
    for ($i = 0; $i -lt $children.Count; $i++) {
        $now = Get-ReloadResources $children[$i]
        $cpu = [math]::Round($now.Cpu - $before[$i].Cpu, 3)
        $pct = [math]::Round(100 * $cpu / $duration, 4)
        Write-Host "P04.06 idle=$stage host=$i ms=$([long]$duration) cpu_ms=$cpu core_pct=$pct private_kib=$($now.Private) working_kib=$($now.Working) handles=$($now.Handles) threads=$($now.Threads)"
    }
}

function Publish-ReloadFile([string]$content) {
    [IO.File]::WriteAllText($staged, $content)
    $start = [Diagnostics.Stopwatch]::GetTimestamp()
    for ($attempt = 0; $attempt -le 5; $attempt++) {
        try {
            [IO.File]::Move($staged, $current, $true)
            $retries.writes++
            return $start
        } catch {
            $code = $_.Exception.GetBaseException().HResult -band 0xffff
            if ($attempt -eq 5 -or -not $retries.ContainsKey($code)) {
                throw "Reload replace failed code=$code attempt=$($attempt + 1) completed=$($retries.writes)"
            }
            $retries[$code]++
            $retries.total++
            [Threading.Thread]::Sleep(2 -shl $attempt)
        }
    }
}

function Get-ReloadLatency([long]$start, [string]$command) {
    Send-ReloadCommand $command
    foreach ($proc in $children) {
        $end = [long](Receive-ReloadLine $proc '^[0-9]+$')
        if ($end -lt $start) {
            throw 'Invalid cross-process timestamp'
        }
        [long][math]::Round(($end - $start) * 1000000.0 / $frequency)
    }
}

function Write-ReloadSummary([string]$label, [long[]]$values) {
    if ($values.Count -ne 1000) {
        throw 'Incomplete propagation sample'
    }
    [Array]::Sort($values)
    Write-Host "P04.06 propagation=$label n=1000 us_p50=$($values[499]) p95=$($values[949]) p99=$($values[989]) max=$($values[999])"
}

try {
    if (-not $IsWindows -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
        throw 'Use Windows x64 PowerShell STA'
    }
    [void][IO.Directory]::CreateDirectory($folder)
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    Write-Host "P04.06 cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) hz=$frequency"
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../target/release/keyink_tsf.dll') -Destination $root
    $body = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nq`t金`nqvlf`t急转`n")
    [IO.File]::WriteAllBytes((Join-Path $root 'keyink-base.snapshot'), ([Security.Cryptography.SHA256]::HashData($body) + $body))
    $off = '{"settings.version":2,"input.autoCommitUnique":false,"shortcuts.ctrlPeriod":false}'
    $on = $off.Replace('ctrlPeriod":false', 'ctrlPeriod":true')
    $null = Publish-ReloadFile $off
    foreach ($i in 0..1) {
        $children += Start-ReloadHost
    }
    Confirm-ReloadPhase 'unloaded'
    Measure-ReloadIdle 'unloaded'
    Send-ReloadCommand 'go'
    foreach ($i in 0..1) {
        $line = Receive-ReloadLine $children[$i] '^keys=before n=250 '
        Write-Host "P04.06 host=$i $line"
    }
    Measure-ReloadIdle 'loaded'
    $samples = [Collections.Generic.List[long]]::new()
    $other = [Collections.Generic.List[long]]::new()
    $both = [Collections.Generic.List[long]]::new()
    for ($round = 1; $round -le 1000; $round++) {
        if ($round % 2 -eq 1) {
            $times = @(Get-ReloadLatency (Publish-ReloadFile $on) 'on')
        } else {
            $times = @(Get-ReloadLatency (Publish-ReloadFile $off) 'off')
        }
        if ($times.Count -ne 2) {
            throw 'Missing host'
        }
        $samples.Add($times[0])
        $other.Add($times[1])
        $both.Add([math]::Max($times[0], $times[1]))
    }
    Write-ReloadSummary 'host0' $samples.ToArray()
    Write-ReloadSummary 'host1' $other.ToArray()
    Write-ReloadSummary 'both' $both.ToArray()
    $null = Publish-ReloadFile '{"settings.version":2,"candidate.pageSize":0}'
    Send-ReloadCommand 'invalid'
    Confirm-ReloadPhase 'retained'
    $recovered = @(Get-ReloadLatency (Publish-ReloadFile $on) 'on')
    $null = Get-ReloadLatency (Publish-ReloadFile $off) 'off'
    Write-Host "P04.06 invalid_hold_ms=250 recovered_us=$($recovered -join ',')"

    # Only the last replacement enables Ctrl+period. Earlier writes vary page size.
    $priorRetries = $retries.total
    $burst = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 0; $i -lt 999; $i++) {
        $null = Publish-ReloadFile ($off.TrimEnd('}') + ',"candidate.pageSize":' + (1 + $i % 9) + '}')
    }
    $last = Publish-ReloadFile $on
    $burst.Stop()
    $final = @(Get-ReloadLatency $last 'on')
    Write-Host "P04.06 burst=1000 retries=$($retries.total - $priorRetries) write_ms=$($burst.ElapsedMilliseconds) final_us=$($final -join ',')"
    $null = Get-ReloadLatency (Publish-ReloadFile $off) 'off'
    Send-ReloadCommand 'end'
    foreach ($i in 0..1) {
        $line = Receive-ReloadLine $children[$i] '^keys=after n=250 '
        Write-Host "P04.06 host=$i $line"
    }
    Confirm-ReloadPhase 'cycles-start'
    $before = @($children | ForEach-Object { Get-ReloadResources $_ })
    Send-ReloadCommand 'go'
    Confirm-ReloadPhase 'cycles-end'
    foreach ($i in 0..1) {
        $now = Get-ReloadResources $children[$i]
        Write-Host "P04.06 host=$i unloads=20 handles=$($before[$i].Handles)->$($now.Handles) threads=$($before[$i].Threads)->$($now.Threads) private_kib=$($before[$i].Private)->$($now.Private)"
    }
    # Keep both CLR processes alive without a loaded DLL for a second snapshot.
    Start-Sleep -Seconds 30
    foreach ($i in 0..1) {
        $now = Get-ReloadResources $children[$i]
        Write-Host "P04.06 host=$i settled_s=30 handles=$($now.Handles) threads=$($now.Threads) private_kib=$($now.Private)"
    }
    Send-ReloadCommand 'go'
    foreach ($proc in $children) {
        if (-not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
            throw 'Reload host failed'
        }
    }
    $ok = $true
} finally {
    foreach ($proc in $children) {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
    Write-Host "P04.06 writes=$($retries.writes) retries=$($retries.total) access=$($retries[5]) sharing=$($retries[32]) lock=$($retries[33])"
    $clock.Stop()
    Write-Host "P04.06 end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($clock.ElapsedMilliseconds) success=$ok"
}
