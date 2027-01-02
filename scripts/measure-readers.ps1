# Four processors in one STA. Masks enumerate live retired versions from bit 0.
$expected = switch ($Processors) {
    'shared' { 8, 8, 0, 0, 0 }
    'early'  { 120, 120, 0, 0, 0 }
    'late'   { 127, 127, 7, 7, 0 }
    'stop'   { 127, 127, 127, 127, 0 }
}
if ($Variant -eq 'handoff' -and $Processors -eq 'late') {
    $expected = 120, 120, 0, 0, 0
}
if ($Variant -eq 'handoff' -and $Processors -eq 'stop') {
    $expected = 120, 120, 120, 120, 0
}
Send-Command 'go'
foreach ($step in 1..8) {
    Confirm-Response "next $step"
    Stage-Revision $step
    Publish-Revision
    Send-Command 'go'
}
$index = 0
foreach ($phase in 'held', 'focus', 'input', 'inactive', 'released') {
    $mask = $expected[$index]
    Confirm-Response "$phase $mask"
    Write-Host "READERS scenario=$Processors rows=$Rows phase=$phase mask=$mask"
    Measure-QuietWindow $children "$Processors-$phase" $Rows
    Send-Command 'go'
    $index++
}
if ($Variant) {
    $line = Read-Checkpoint $children[0]
    if ($line -cnotmatch '^ticks( [0-9]+){10}$') {
        throw 'Missing timing evidence'
    }
    Write-Host "PAIR $Variant $Processors $Rows $line"
    Send-Command 'go'
}
if ($env:KEYINK_DROP_TRACE -eq '1') {
    $order = @('0 0', '1 0', '2 0', '3 0')
    if ($Processors -eq 'late') {
        $order = @('0 0', '1 0', '1 1', '2 0', '3 0')
    }
    foreach ($pair in $order) {
        $line = Read-Checkpoint $children[0]
        if ($line -cnotmatch "^drop $pair( [0-9]+){6}$") {
            throw 'Invalid release timing or sequence'
        }
        Write-Host "TRACE $Variant $Processors $Rows $line"
        Send-Command 'go'
    }
    foreach ($stage in 'test', 'inactive', 'release') {
        if ($stage -eq 'test' -and $Processors -eq 'stop') {
            continue
        }
        $indices = 3..0
        if ($stage -eq 'test') {
            $indices = 0..3
        }
        foreach ($id in $indices) {
            $line = Read-Checkpoint $children[0]
            $fields = 4
            if ($env:KEYINK_RECLAIM -eq 'reclaim') {
                $fields = 6
            }
            if ($line -cnotmatch "^phase $stage $id( [0-9]+){$fields}$") {
                throw 'Invalid retirement stage or sequence'
            }
            Write-Host "RETIRE $Variant $Processors $Rows $line"
            Send-Command 'go'
        }
    }
}
Confirm-Response 'done'
if (-not $children[0].WaitForExit(15000) -or $children[0].ExitCode -ne 0 -or
    $metrics.points -ne 5 -or $metrics.published -ne 8) {
    throw 'Incomplete processor run'
}
Write-Host "READERS-END scenario=$Processors rows=$Rows retries=$($retries[5]+$retries[32]+$retries[33])"
