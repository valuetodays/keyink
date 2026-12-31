# Isolated synthetic hosts only. Shared startup, timeouts and cleanup in measure-stream.
. (Join-Path $PSScriptRoot 'resource-points.ps1')
$metrics.published = 0
$updates = $Factor -in 'C', 'D'
$typing = $Factor -in 'B', 'D'
function Stage-Revision([int]$number) {
    $tail = "A`tqvlf`t墨迹`nA`tqvlf`t甲词`nH`tqvlf`t急转`n"
    if ($number % 2 -eq 0) {
        $tail = "A`tqvlf`t键墨`nA`tqvlf`t乙词`nH`tqvlf`t急转`n"
    }
    if ($Processors) {
        $tail = "A`tqvlf`t词$number`nA`tqvlf`t次$number`nH`tqvlf`t急转`n"
    }
    $body = "keyink-personal-v1`t$number`n" + $prefix + $tail
    $bytes = [Text.Encoding]::UTF8.GetBytes($body)
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
}
function Publish-Revision {
    for ($attempt = 0; $attempt -le 5; $attempt++) {
        try {
            [IO.File]::Move($stage, $live, $true)
            $metrics.published++
            break
        } catch {
            $code = $_.Exception.GetBaseException().HResult -band 0xffff
            if ($attempt -eq 5 -or -not $retries.ContainsKey($code)) {
                throw "Personal replace failed code=$code rows=$rows step=$step attempt=$($attempt + 1)"
            }
            $retries[$code]++
            [Threading.Thread]::Sleep(2 -shl $attempt)
        }
    }
}
function Send-Command([string]$value) {
    foreach ($proc in $children) {
        $proc.StandardInput.WriteLine($value)
    }
}
function Confirm-Response([string]$expected) {
    foreach ($proc in $children) {
        if ((Read-Checkpoint $proc) -cne $expected) {
            throw "Factor checkpoint failed group=$Factor step=$step"
        }
    }
}
$step = 0
if ($Processors) {
    . (Join-Path $PSScriptRoot 'measure-readers.ps1')
    return
}
Stage-Revision 1
Publish-Revision
Send-Command $Factor
Confirm-Response 'warm'
Measure-QuietWindow $children "$Factor-idle" 0
$number = 1
$writes = 3
$late = 0
foreach ($step in 1..36) {
    # Stage in the isolated parent, outside the watched directory, even for controls.
    Stage-Revision ($step + 1)
    $first = Read-ResourcePoint $children
    Send-Command 'begin'
    Confirm-Response 'armed'
    if ($updates) {
        Publish-Revision
        $number++
    }
    if ($typing) {
        $writes += 12
    }
    Send-Command 'run'
    Confirm-Response "$step $number $writes"
    $remaining = 1000 - ([Diagnostics.Stopwatch]::GetTimestamp() - $first[0]) * 1000.0 / $hz
    if ($remaining -gt 0) {
        Start-Sleep -Milliseconds ([int][Math]::Ceiling($remaining))
    } else {
        $late++
    }
    Write-ResourceDelta $children "$Factor-active" $step $first
    if ($step % 6 -eq 0) {
        Measure-QuietWindow $children "$Factor-idle" $step
    }
}
Send-Command 'stop'
Confirm-Response "readers $Factor $number $writes"
Write-Host "READERS group=$Factor hosts=$Workers checked_steps=36 final_preflight=ok"
foreach ($proc in $children) {
    if ((Read-Checkpoint $proc) -cne 'done' -or -not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
        throw 'Factor host cleanup failed'
    }
}
if ($metrics.points -ne 43 -or $metrics.published -ne (1 + 36 * [int]$updates) -or
    $writes -ne (3 + 432 * [int]$typing)) {
    throw 'Incomplete factor matrix'
}
Write-Host "FACTOR group=$Factor hosts=$Workers points=$($metrics.points) late=$late revisions=$number measured_writes_per_host=$($writes - 3) retries=$($retries[5]+$retries[32]+$retries[33])"
