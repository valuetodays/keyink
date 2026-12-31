# Four processors in one STA. Masks enumerate live retired versions from bit 0.
$expected = switch ($Processors) {
    'shared' { 8, 8, 0, 0, 0 }
    'early'  { 120, 120, 0, 0, 0 }
    'late'   { 127, 127, 7, 7, 0 }
    'stop'   { 127, 127, 127, 127, 0 }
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
Confirm-Response 'done'
if (-not $children[0].WaitForExit(15000) -or $children[0].ExitCode -ne 0 -or
    $metrics.points -ne 5 -or $metrics.published -ne 8) {
    throw 'Incomplete processor run'
}
Write-Host "READERS-END scenario=$Processors rows=$Rows retries=$($retries[5]+$retries[32]+$retries[33])"
