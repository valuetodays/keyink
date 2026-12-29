# Loaded only by measure-hosts.ps1 in the isolated memory trial.
$memory = @{
    points = 0
    updates = 0
    polls = 0
    maximum = [long[]]::new(2 * ($Workers + 1))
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
    if ($fields.Count -ne $Workers) {
        throw 'Missing live hosts'
    }
    $memory.points++
    $values = for ($k = 0; $k -lt $Workers; $k++) {
        $key = [char](97 + $k)
        "$key=$($fields[$k])"
    }
    Write-Host "$trial rows=$MemoryRows phase=$phase $($values -join ' ')"
}

function Update-HostPeak {
    $stride = $Workers + 1
    $values = [long[]]::new(2 * $stride)
    for ($k = 0; $k -lt $Workers; $k++) {
        $process = $children[$k]
        $process.Refresh()
        $values[$k] = $process.PrivateMemorySize64
        $values[$stride + $k] = $process.WorkingSet64
        $values[$Workers] += $values[$k]
        $values[$stride + $Workers] += $values[$stride + $k]
    }
    for ($k = 0; $k -lt $values.Length; $k++) {
        if ($values[$k] -le 0) {
            throw 'Invalid host memory sample'
        }
        $memory.maximum[$k] = [Math]::Max($memory.maximum[$k], [long]$values[$k])
    }
    $memory.polls++
}

function Wait-HostSamples {
    $tasks = @()
    foreach ($process in $children) {
        $tasks += $process.StandardOutput.ReadLineAsync()
    }
    if ($tasks.Count -ne $Workers) {
        throw 'Missing pending host readbacks'
    }
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        Update-HostPeak
        $ready = $true
        foreach ($readback in $tasks) {
            if (-not $readback.IsCompleted) {
                $ready = $false
                break
            }
        }
        if ($ready) {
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
        if ($memory.polls -lt 1) {
            throw 'Missing memory polls'
        }
        $values = $memory.maximum -join ','
        Write-Host "$trial rows=$MemoryRows through=$stepNumber polls=$($memory.polls) maxima=$values"
        $memory.maximum = [long[]]::new(2 * ($Workers + 1))
        $memory.polls = 0
    }
}
