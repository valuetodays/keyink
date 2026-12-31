#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Dll, [int]$Workers, [int]$Rows, [switch]$Split)
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$hz = [Diagnostics.Stopwatch]::Frequency
$path = (Resolve-Path -LiteralPath $Dll).Path
$isolated = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$folder = Join-Path $isolated 'KeyInk'
$children = @()
$ok = $false
$published = 0
$retries = @{ 5 = 0; 32 = 0; 33 = 0 }
Write-Host "STREAM start=$([DateTimeOffset]::UtcNow.ToString('o')) hosts=$Workers rows=$Rows hz=$hz expected_s=5-90"
function Start-TrialHost {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['KEYINK_TRIAL_DLL'] = $path
    $info.Environment['LOCALAPPDATA'] = $isolated
    $info.Environment['KEYINK_STREAM_SPLIT'] = [string][int]$Split.IsPresent
    $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
[ProbeCheck]::RunStream($env:KEYINK_TRIAL_DLL)
'@
    foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
        $info.ArgumentList.Add($arg)
    }
    return [Diagnostics.Process]::Start($info)
}

function Read-Checkpoint($proc) {
    $task = $proc.StandardOutput.ReadLineAsync()
    if (-not $task.Wait(45000) -or $null -eq $task.Result) {
        throw 'Stream timeout or premature exit'
    }
    return $task.Result
}
function Read-Peak($proc, $phase, [long[]]$stats) {
    $line = Read-Checkpoint $proc
    if ($line -notmatch '^\d+( \d+){13}($proc) {
    $proc.StandardInput.WriteLine('stop')
    if ((Read-Checkpoint $proc) -cne 'done' -or -not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
        throw 'Stream cleanup failed'
    }
}
try {
    [void][IO.Directory]::CreateDirectory($folder)
    [IO.File]::WriteAllText((Join-Path $folder 'settings.json'), '{"settings.version":2,"input.autoCommitUnique":false}')
    $stage = Join-Path $isolated 'next.v1'
    $live = Join-Path $folder 'personal.v1'
    $builder = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt [Math]::Floor($rows / 10); $i++) {
        $key = 'a' + [char][int](97 + [Math]::Floor($i / 625)) + [char][int](97 + [Math]::Floor($i / 25) % 25) + [char](97 + $i % 25)
        $limit = 8
        if ($i + 1 -eq $rows / 10) {
            $limit = 7
        }
        for ($j = 0; $j -lt $limit; $j++) {
            [void]$builder.Append("A`t$key`t样例$j`n")
        }
        if ($i + 1 -lt $rows / 10) {
            [void]$builder.Append("P`t$key`t样例7`nH`t$key`t样例0`n")
        }
    }
    $prefix = $builder.ToString()
    foreach ($n in 1..$Workers) {
        $children += Start-TrialHost
    }
    $counts = @{}
    foreach ($proc in $children) {
        if ((Read-Checkpoint $proc) -cne 'ready') {
            throw 'Stream start failed'
        }
        $counts[$proc.Id] = 1
    }
    $times = [Collections.Generic.List[long]]::new()
    $version = 0
    $active = $Workers
    $peak = -1
    $total = 0
    $overlap = 0
    foreach ($step in 1..13) {
        if ($step -eq 10 -and $Workers -gt 1) {
            $active--
            Stop-TrialHost $children[$active]
        }
        $participants = $children[0..($active - 1)]
        $mode = 'live'
        if ($step -in 2, 6, 10) {
            $mode = 'hold'
        }
        if ($step -eq 5) {
            $mode = 'bad'
        }
        $tail = "A`tqvlf`t墨迹`nA`tqvlf`t甲词`nH`tqvlf`t急转`n"
        if ($version % 2) {
            $tail = "A`tqvlf`t键墨`nA`tqvlf`t乙词`nH`tqvlf`t急转`n"
        }
        $body = "keyink-personal-v1`t$step`n" + $prefix + $tail
        $bytes = [Text.Encoding]::UTF8.GetBytes($body)
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if ($mode -eq 'bad') {
            $hash = '0' * 64
        } else {
            $version++
        }
        [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
        foreach ($proc in $participants) {
            $proc.StandardInput.WriteLine($mode)
        }
        foreach ($proc in $participants) {
            if ((Read-Checkpoint $proc) -cne 'armed') {
                throw 'Missing composition'
            }
        }
        $start = [Diagnostics.Stopwatch]::GetTimestamp()
        for ($attempt = 0; $attempt -le 5; $attempt++) {
            try {
                [IO.File]::Move($stage, $live, $true)
                $published++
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
        foreach ($proc in $participants) {
            if ($mode -ne 'live') {
                $proc.StandardInput.WriteLine('resume')
            }
            $proc.StandardInput.WriteLine([string]$start)
        }
        $sizes = @{}
        $latest = $start
        $id = 0
        foreach ($proc in $participants) {
            $line = Read-Checkpoint $proc
            if ($line -notmatch '^\d+( \d+){10}$') {
                throw 'Malformed stream metrics'
            }
            [long[]]$v = $line.Split(' ')
            $counts[$proc.Id] += $v[3] + 3 + [int]($mode -ne 'live')
            if ($v[1] -le $start -or $v[1] -gt [Diagnostics.Stopwatch]::GetTimestamp() -or
                $v[4] -gt $v[5] -or $v[5] -gt $v[6] -or $v[6] -gt $v[7] -or
                $v[8] -lt 1 -or $v[8] -gt $v[3] -or $v[9] -ne $counts[$proc.Id] -or
                $v[10] -lt 1 -or $v[10] -gt $v[3]) {
                throw "Invalid stream metrics step=$step host=$id"
            }
            if ($mode -eq 'live' -and ($v[0] -ge $start -or $v[3] -le $v[10])) {
                throw "Missing overlap step=$step host=$id"
            }
            $latest = [Math]::Max($latest, $v[1])
            $total += $v[3]
            $overlap += $v[10]
            Write-Host "ROUND step=$step mode=$mode host=$id n=$($v[3]) window=$($v[10]) ticks_p50=$($v[4]) p95=$($v[5]) p99=$($v[6]) max=$($v[7]) index=$($v[8]) writes=$($v[9])"
            if ($Split) {
                $sizes[$proc.Id] = $v[3]
                Read-Peak $proc 'change' $v[3..8]
            }
            $id++
        }
        if ($Split) {
            foreach ($proc in $participants) {
                $proc.StandardInput.WriteLine('steady')
            }
            $id = 0
            foreach ($proc in $participants) {
                $line = Read-Checkpoint $proc
                if ($line -notmatch '^\d+( \d+){6} 'bad') {
            $us = [long](($latest - $start) * 1000000.0 / $hz)
            $times.Add($us)
            if ($us -gt $peak) {
                $peak = $us
                $at = $step
            }
            Write-Host "VISIBLE step=$step hosts=$active mode=$mode us=$us"
        }
    }
    foreach ($proc in $participants) {
        Stop-TrialHost $proc
    }
    if ($times.Count -ne 12 -or $published -ne 13) {
        throw 'Incomplete stream matrix'
    }
    $times.Sort()
    Write-Host "RESULT hosts=$Workers rows=$Rows rounds=$total window=$overlap n=12 us_p50=$($times[5]) p95=$($times[11]) p99=$($times[11]) max=$peak step=$at retries=$($retries[5]+$retries[32]+$retries[33])"
    $ok = $true
} finally {
    foreach ($proc in $children) {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
    if (Test-Path -LiteralPath $isolated) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    Write-Host "STREAM end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) success=$ok"
}
) {
        throw 'Invalid peak fields'
    }
    [long[]]$parts = $line.Split(' ')
    $sum = $parts[11] + $parts[12]
    foreach ($i in 0..9) {
        $sum += $parts[$i]
    }
    if ($parts[10] -gt $parts[9] -or $sum -gt $stats[4] -or
        $stats[1] -gt $stats[2] -or $stats[2] -gt $stats[3] -or $stats[3] -gt $stats[4] -or
        $stats[5] -lt 1 -or $stats[5] -gt $stats[0]) {
        throw 'Peak accounting failed'
    }
    Write-Host "TAIL $Workers $active $step $mode $id $phase $hz $($stats -join ' ') $line"
}
function Stop-TrialHost($proc) {
    $proc.StandardInput.WriteLine('stop')
    if ((Read-Checkpoint $proc) -cne 'done' -or -not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
        throw 'Stream cleanup failed'
    }
}
try {
    [void][IO.Directory]::CreateDirectory($folder)
    [IO.File]::WriteAllText((Join-Path $folder 'settings.json'), '{"settings.version":2,"input.autoCommitUnique":false}')
    $stage = Join-Path $isolated 'next.v1'
    $live = Join-Path $folder 'personal.v1'
    $builder = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt [Math]::Floor($rows / 10); $i++) {
        $key = 'a' + [char][int](97 + [Math]::Floor($i / 625)) + [char][int](97 + [Math]::Floor($i / 25) % 25) + [char](97 + $i % 25)
        $limit = 8
        if ($i + 1 -eq $rows / 10) {
            $limit = 7
        }
        for ($j = 0; $j -lt $limit; $j++) {
            [void]$builder.Append("A`t$key`t样例$j`n")
        }
        if ($i + 1 -lt $rows / 10) {
            [void]$builder.Append("P`t$key`t样例7`nH`t$key`t样例0`n")
        }
    }
    $prefix = $builder.ToString()
    foreach ($n in 1..$Workers) {
        $children += Start-TrialHost
    }
    $counts = @{}
    foreach ($proc in $children) {
        if ((Read-Checkpoint $proc) -cne 'ready') {
            throw 'Stream start failed'
        }
        $counts[$proc.Id] = 1
    }
    $times = [Collections.Generic.List[long]]::new()
    $version = 0
    $active = $Workers
    $peak = -1
    $total = 0
    $overlap = 0
    foreach ($step in 1..13) {
        if ($step -eq 10 -and $Workers -gt 1) {
            $active--
            Stop-TrialHost $children[$active]
        }
        $participants = $children[0..($active - 1)]
        $mode = 'live'
        if ($step -in 2, 6, 10) {
            $mode = 'hold'
        }
        if ($step -eq 5) {
            $mode = 'bad'
        }
        $tail = "A`tqvlf`t墨迹`nA`tqvlf`t甲词`nH`tqvlf`t急转`n"
        if ($version % 2) {
            $tail = "A`tqvlf`t键墨`nA`tqvlf`t乙词`nH`tqvlf`t急转`n"
        }
        $body = "keyink-personal-v1`t$step`n" + $prefix + $tail
        $bytes = [Text.Encoding]::UTF8.GetBytes($body)
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if ($mode -eq 'bad') {
            $hash = '0' * 64
        } else {
            $version++
        }
        [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
        foreach ($proc in $participants) {
            $proc.StandardInput.WriteLine($mode)
        }
        foreach ($proc in $participants) {
            if ((Read-Checkpoint $proc) -cne 'armed') {
                throw 'Missing composition'
            }
        }
        $start = [Diagnostics.Stopwatch]::GetTimestamp()
        for ($attempt = 0; $attempt -le 5; $attempt++) {
            try {
                [IO.File]::Move($stage, $live, $true)
                $published++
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
        foreach ($proc in $participants) {
            if ($mode -ne 'live') {
                $proc.StandardInput.WriteLine('resume')
            }
            $proc.StandardInput.WriteLine([string]$start)
        }
        $latest = $start
        $id = 0
        foreach ($proc in $participants) {
            $line = Read-Checkpoint $proc
            if ($line -notmatch '^\d+( \d+){10}$') {
                throw 'Malformed stream metrics'
            }
            [long[]]$v = $line.Split(' ')
            $counts[$proc.Id] += $v[3] + 3 + [int]($mode -ne 'live')
            if ($v[1] -le $start -or $v[1] -gt [Diagnostics.Stopwatch]::GetTimestamp() -or
                $v[4] -gt $v[5] -or $v[5] -gt $v[6] -or $v[6] -gt $v[7] -or
                $v[8] -lt 1 -or $v[8] -gt $v[3] -or $v[9] -ne $counts[$proc.Id] -or
                $v[10] -lt 1 -or $v[10] -gt $v[3]) {
                throw "Invalid stream metrics step=$step host=$id"
            }
            if ($mode -eq 'live' -and ($v[0] -ge $start -or $v[3] -le $v[10])) {
                throw "Missing overlap step=$step host=$id"
            }
            $latest = [Math]::Max($latest, $v[1])
            $total += $v[3]
            $overlap += $v[10]
            Write-Host "ROUND step=$step mode=$mode host=$id n=$($v[3]) window=$($v[10]) ticks_p50=$($v[4]) p95=$($v[5]) p99=$($v[6]) max=$($v[7]) index=$($v[8]) writes=$($v[9])"
            $id++
        }
        if ($mode -ne 'bad') {
            $us = [long](($latest - $start) * 1000000.0 / $hz)
            $times.Add($us)
            if ($us -gt $peak) {
                $peak = $us
                $at = $step
            }
            Write-Host "VISIBLE step=$step hosts=$active mode=$mode us=$us"
        }
    }
    foreach ($proc in $participants) {
        Stop-TrialHost $proc
    }
    if ($times.Count -ne 12 -or $published -ne 13) {
        throw 'Incomplete stream matrix'
    }
    $times.Sort()
    Write-Host "RESULT hosts=$Workers rows=$Rows rounds=$total window=$overlap n=12 us_p50=$($times[5]) p95=$($times[11]) p99=$($times[11]) max=$peak step=$at retries=$($retries[5]+$retries[32]+$retries[33])"
    $ok = $true
} finally {
    foreach ($proc in $children) {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
    if (Test-Path -LiteralPath $isolated) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    Write-Host "STREAM end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) success=$ok"
}
) {
                    throw 'Malformed steady metrics'
                }
                [long[]]$fixed = $line.Split(' ')
                $counts[$proc.Id] += $sizes[$proc.Id]
                if ($fixed[0] -ne $sizes[$proc.Id] -or $fixed[6] -ne $counts[$proc.Id]) {
                    throw 'Steady count mismatch'
                }
                Read-Peak $proc 'steady' $fixed[0..5]
                $id++
            }
        }
        if ($mode -ne 'bad') {
            $us = [long](($latest - $start) * 1000000.0 / $hz)
            $times.Add($us)
            if ($us -gt $peak) {
                $peak = $us
                $at = $step
            }
            Write-Host "VISIBLE step=$step hosts=$active mode=$mode us=$us"
        }
    }
    foreach ($proc in $participants) {
        Stop-TrialHost $proc
    }
    if ($times.Count -ne 12 -or $published -ne 13) {
        throw 'Incomplete stream matrix'
    }
    $times.Sort()
    Write-Host "RESULT hosts=$Workers rows=$Rows rounds=$total window=$overlap n=12 us_p50=$($times[5]) p95=$($times[11]) p99=$($times[11]) max=$peak step=$at retries=$($retries[5]+$retries[32]+$retries[33])"
    $ok = $true
} finally {
    foreach ($proc in $children) {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
    if (Test-Path -LiteralPath $isolated) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    Write-Host "STREAM end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) success=$ok"
}
) {
        throw 'Invalid peak fields'
    }
    [long[]]$parts = $line.Split(' ')
    $sum = $parts[11] + $parts[12]
    foreach ($i in 0..9) {
        $sum += $parts[$i]
    }
    if ($parts[10] -gt $parts[9] -or $sum -gt $stats[4] -or
        $stats[1] -gt $stats[2] -or $stats[2] -gt $stats[3] -or $stats[3] -gt $stats[4] -or
        $stats[5] -lt 1 -or $stats[5] -gt $stats[0]) {
        throw 'Peak accounting failed'
    }
    Write-Host "TAIL $Workers $active $step $mode $id $phase $hz $($stats -join ' ') $line"
}
function Stop-TrialHost($proc) {
    $proc.StandardInput.WriteLine('stop')
    if ((Read-Checkpoint $proc) -cne 'done' -or -not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
        throw 'Stream cleanup failed'
    }
}
try {
    [void][IO.Directory]::CreateDirectory($folder)
    [IO.File]::WriteAllText((Join-Path $folder 'settings.json'), '{"settings.version":2,"input.autoCommitUnique":false}')
    $stage = Join-Path $isolated 'next.v1'
    $live = Join-Path $folder 'personal.v1'
    $builder = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt [Math]::Floor($rows / 10); $i++) {
        $key = 'a' + [char][int](97 + [Math]::Floor($i / 625)) + [char][int](97 + [Math]::Floor($i / 25) % 25) + [char](97 + $i % 25)
        $limit = 8
        if ($i + 1 -eq $rows / 10) {
            $limit = 7
        }
        for ($j = 0; $j -lt $limit; $j++) {
            [void]$builder.Append("A`t$key`t样例$j`n")
        }
        if ($i + 1 -lt $rows / 10) {
            [void]$builder.Append("P`t$key`t样例7`nH`t$key`t样例0`n")
        }
    }
    $prefix = $builder.ToString()
    foreach ($n in 1..$Workers) {
        $children += Start-TrialHost
    }
    $counts = @{}
    foreach ($proc in $children) {
        if ((Read-Checkpoint $proc) -cne 'ready') {
            throw 'Stream start failed'
        }
        $counts[$proc.Id] = 1
    }
    $times = [Collections.Generic.List[long]]::new()
    $version = 0
    $active = $Workers
    $peak = -1
    $total = 0
    $overlap = 0
    foreach ($step in 1..13) {
        if ($step -eq 10 -and $Workers -gt 1) {
            $active--
            Stop-TrialHost $children[$active]
        }
        $participants = $children[0..($active - 1)]
        $mode = 'live'
        if ($step -in 2, 6, 10) {
            $mode = 'hold'
        }
        if ($step -eq 5) {
            $mode = 'bad'
        }
        $tail = "A`tqvlf`t墨迹`nA`tqvlf`t甲词`nH`tqvlf`t急转`n"
        if ($version % 2) {
            $tail = "A`tqvlf`t键墨`nA`tqvlf`t乙词`nH`tqvlf`t急转`n"
        }
        $body = "keyink-personal-v1`t$step`n" + $prefix + $tail
        $bytes = [Text.Encoding]::UTF8.GetBytes($body)
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if ($mode -eq 'bad') {
            $hash = '0' * 64
        } else {
            $version++
        }
        [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
        foreach ($proc in $participants) {
            $proc.StandardInput.WriteLine($mode)
        }
        foreach ($proc in $participants) {
            if ((Read-Checkpoint $proc) -cne 'armed') {
                throw 'Missing composition'
            }
        }
        $start = [Diagnostics.Stopwatch]::GetTimestamp()
        for ($attempt = 0; $attempt -le 5; $attempt++) {
            try {
                [IO.File]::Move($stage, $live, $true)
                $published++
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
        foreach ($proc in $participants) {
            if ($mode -ne 'live') {
                $proc.StandardInput.WriteLine('resume')
            }
            $proc.StandardInput.WriteLine([string]$start)
        }
        $latest = $start
        $id = 0
        foreach ($proc in $participants) {
            $line = Read-Checkpoint $proc
            if ($line -notmatch '^\d+( \d+){10}$') {
                throw 'Malformed stream metrics'
            }
            [long[]]$v = $line.Split(' ')
            $counts[$proc.Id] += $v[3] + 3 + [int]($mode -ne 'live')
            if ($v[1] -le $start -or $v[1] -gt [Diagnostics.Stopwatch]::GetTimestamp() -or
                $v[4] -gt $v[5] -or $v[5] -gt $v[6] -or $v[6] -gt $v[7] -or
                $v[8] -lt 1 -or $v[8] -gt $v[3] -or $v[9] -ne $counts[$proc.Id] -or
                $v[10] -lt 1 -or $v[10] -gt $v[3]) {
                throw "Invalid stream metrics step=$step host=$id"
            }
            if ($mode -eq 'live' -and ($v[0] -ge $start -or $v[3] -le $v[10])) {
                throw "Missing overlap step=$step host=$id"
            }
            $latest = [Math]::Max($latest, $v[1])
            $total += $v[3]
            $overlap += $v[10]
            Write-Host "ROUND step=$step mode=$mode host=$id n=$($v[3]) window=$($v[10]) ticks_p50=$($v[4]) p95=$($v[5]) p99=$($v[6]) max=$($v[7]) index=$($v[8]) writes=$($v[9])"
            $id++
        }
        if ($mode -ne 'bad') {
            $us = [long](($latest - $start) * 1000000.0 / $hz)
            $times.Add($us)
            if ($us -gt $peak) {
                $peak = $us
                $at = $step
            }
            Write-Host "VISIBLE step=$step hosts=$active mode=$mode us=$us"
        }
    }
    foreach ($proc in $participants) {
        Stop-TrialHost $proc
    }
    if ($times.Count -ne 12 -or $published -ne 13) {
        throw 'Incomplete stream matrix'
    }
    $times.Sort()
    Write-Host "RESULT hosts=$Workers rows=$Rows rounds=$total window=$overlap n=12 us_p50=$($times[5]) p95=$($times[11]) p99=$($times[11]) max=$peak step=$at retries=$($retries[5]+$retries[32]+$retries[33])"
    $ok = $true
} finally {
    foreach ($proc in $children) {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
    if (Test-Path -LiteralPath $isolated) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    Write-Host "STREAM end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) success=$ok"
}
