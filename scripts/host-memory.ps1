# Loaded only by measure-hosts.ps1 in the isolated memory trial.
$memory = @{
    points = 0
    updates = 0
    polls = 0
    maximum = [long[]]::new(6)
}
function Read-HostPoint([string]$phase) {
    $fields = @()
    foreach ($process in $children) {
        $process.Refresh()
        $privateBytes = $process.PrivateMemorySize64
        $working = $process.WorkingSet64
        $peak = $process.PeakWorkingSet64
        $handles = $process.HandleCount
        $threads = $process.Threads.Count
        if ($process.HasExited -or [Math]::Min($privateBytes, $working) -le 0 -or
            $peak -le 0 -or $handles -le 0 -or $threads -le 0) {
            throw "Invalid host counters at $phase"
        }
        $fields += "$privateBytes,$working,$peak,$handles,$threads"
    }
    if ($fields.Count -ne 2) {
        throw 'Expected two live hosts'
    }
    $memory.points++
    Write-Host "P05.12F rows=$MemoryRows phase=$phase a=$($fields[0]) b=$($fields[1])"
}

function Update-HostPeak {
    $a = $children[0]
    $b = $children[1]
    $a.Refresh()
    $b.Refresh()
    $pa = $a.PrivateMemorySize64
    $pb = $b.PrivateMemorySize64
    $wa = $a.WorkingSet64
    $wb = $b.WorkingSet64
    $values = @($pa, $pb, ($pa + $pb), $wa, $wb, ($wa + $wb))
    for ($k = 0; $k -lt 6; $k++) {
        if ($values[$k] -le 0) {
            throw 'Invalid host memory sample'
        }
        $memory.maximum[$k] = [Math]::Max($memory.maximum[$k], [long]$values[$k])
    }
    $memory.polls++
}

function Wait-HostSamples {
    $tasks = @($children[0].StandardOutput.ReadLineAsync(), $children[1].StandardOutput.ReadLineAsync())
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        Update-HostPeak
        if ($tasks[0].IsCompleted -and $tasks[1].IsCompleted) {
            break
        }
        if ($limit.ElapsedMilliseconds -ge 30000) {
            throw 'Memory readback timed out'
        }
        [Threading.Thread]::Sleep(5)
    } while ($true)
    return $tasks
}

function Complete-HostUpdate {
    $memory.updates++
    $stepNumber = $memory.updates
    if ($stepNumber -in 1, 2, 22, 44, 66) {
        Read-HostPoint "read$stepNumber"
    }
    if ($stepNumber -in 1, 22, 44, 66) {
        $values = $memory.maximum -join ','
        Write-Host "P05.12F rows=$MemoryRows through=$stepNumber polls=$($memory.polls) maxima=$values"
        $memory.maximum = [long[]]::new(6)
        $memory.polls = 0
    }
}
