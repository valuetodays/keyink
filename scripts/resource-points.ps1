# All readings are sums over the same surviving synthetic child processes.
function Read-ResourcePoint($pool) {
    $cpu = $privateBytes = $working = $handles = $threads = 0L
    foreach ($childProc in $pool) {
        $childProc.Refresh()
        if ($childProc.HasExited) {
            throw 'Premature host exit'
        }
        $cpu += $childProc.TotalProcessorTime.Ticks
        $privateBytes += $childProc.PrivateMemorySize64
        $working += $childProc.WorkingSet64
        $handles += $childProc.HandleCount
        $threads += $childProc.Threads.Count
    }
    if ([Math]::Min($privateBytes, $working) -le 0 -or $handles -le 0 -or $threads -lt $pool.Count) {
        throw 'Invalid process counts'
    }
    return @([Diagnostics.Stopwatch]::GetTimestamp(), $cpu, $privateBytes, $working, $handles, $threads)
}
function Write-ResourceDelta($pool, $phase, $number, $first) {
    $last = Read-ResourcePoint $pool
    $elapsed = $last[0] - $first[0]
    $ticks = $last[1] - $first[1]
    if ($elapsed -le 0 -or $ticks -lt 0) {
        throw 'Invalid process interval'
    }
    Write-Host "RES $Workers $($pool.Count) $phase $number $hz $elapsed $ticks $($last[2]) $($last[3]) $($last[4]) $($last[5])"
    $metrics.points++
}
function Measure-QuietWindow($pool, $phase, $number) {
    Start-Sleep -Seconds 1
    if ($Sample) {
        $first = Read-ResourcePoint $pool
    }
    Start-Sleep -Seconds 3
    if ($Sample) {
        Write-ResourceDelta $pool $phase $number $first
    }
}
