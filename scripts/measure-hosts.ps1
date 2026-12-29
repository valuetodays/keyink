#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Dll,
    [ValidateRange(1, 10)][int]$Rounds = 3,
    [ValidateRange(1, 8)][int]$Workers = 4,
    [switch]$CheckReload,
    [ValidateSet(0, 2, 1000, 10000, 100000)][int]$MemoryRows = 0
)
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$path = (Resolve-Path -LiteralPath $Dll).Path
Write-Host "HOSTS start=$([DateTimeOffset]::UtcNow.ToString('o')) rounds=$Rounds workers=$Workers"
$isolated = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$folder = Join-Path $isolated 'KeyInk'
$label = 'P05.10C'
$complete = $false
if ($MemoryRows) {
    if (-not $CheckReload -or $Workers -notin 1, 2, 4, 8 -or $Rounds -ne 1) {
        throw 'Memory trial requires one reload round and 1, 2, 4 or 8 workers'
    }
    . (Join-Path $PSScriptRoot 'host-memory.ps1')
    $trial = 'P05.12F'
    $label = 'P05.12F-scale'
    if ($Workers -ne 2) {
        $trial = "P05.12G hosts=$Workers"
        $label = "P05.12G-scale workers=$Workers"
    }
    Write-Host "$trial start=$([DateTimeOffset]::UtcNow.ToString('o')) rows=$MemoryRows expected_s=15-150"
}
function Publish-Preferences([bool]$automatic) {
    $staged = Join-Path $folder 'staged.json'
    $json = @{ 'settings.version' = 2; 'input.autoCommitUnique' = $automatic } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText($staged, $json)
    [IO.File]::Move($staged, (Join-Path $folder 'settings.json'), $true)
}
function Publish-Personal([int]$number, [bool]$usePersonal) {
    $body = "keyink-personal-v1`t$number`n"
    if ($usePersonal) {
        $body += "A`tqvlf`t墨迹`nH`tqvlf`t急转`n"
    }
    $bytes = [Text.Encoding]::UTF8.GetBytes($body)
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    $stage = Join-Path $folder 'personal.new'
    [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
    [IO.File]::Move($stage, (Join-Path $folder 'personal.v1'), $true)
}
function Measure-PersonalScale([int]$generation) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $hz = [Diagnostics.Stopwatch]::Frequency
    $ok = $false
    $published = 0
    $readbacks = 0
    $allTimes = [Collections.Generic.List[long]]::new()
    $retries = @{ 5 = 0; 32 = 0; 33 = 0 }
    Write-Host "$label start=$([DateTimeOffset]::UtcNow.ToString('o')) hz=$hz expected_s=10-60"
    try {
        $stage = Join-Path $isolated 'next.v1'
        $live = Join-Path $folder 'personal.v1'
        $sizes = @(1000, 10000, 100000)
        if ($MemoryRows) {
            $sizes = @($MemoryRows, $MemoryRows, $MemoryRows)
        }
        foreach ($rows in $sizes) {
            $builder = [Text.StringBuilder]::new()
            for ($i = 0; $i -lt [Math]::Floor($rows / 10); $i++) {
                $key = 'a' + [char][int](97 + [Math]::Floor($i / 625)) + [char][int](97 + [Math]::Floor($i / 25) % 25) + [char](97 + $i % 25)
                for ($j = 0; $j -lt 8; $j++) {
                    [void]$builder.Append("A`t$key`t样例$j`n")
                }
                if ($i + 1 -lt $rows / 10) {
                    [void]$builder.Append("P`t$key`t样例7`nH`t$key`t样例0`n")
                }
            }
            $prefix = $builder.ToString()
            $samples = [Collections.Generic.List[long]]::new()
            foreach ($step in 0..21) {
                $generation++
                $tail = "A`tqvlf`t急转`nP`tqvlf`t急转`n"
                if ($step % 2 -eq 0) {
                    $tail = "A`tqvlf`t墨迹`nH`tqvlf`t急转`n"
                }
                $body = "keyink-personal-v1`t$generation`n" + $prefix + $tail
                $bytes = [Text.Encoding]::UTF8.GetBytes($body)
                $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
                [IO.File]::WriteAllText($stage, $hash.ToLowerInvariant() + "`n" + $body)
                $start = [Diagnostics.Stopwatch]::GetTimestamp()
                if ($MemoryRows) {
                    Update-HostPeak
                }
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
                foreach ($proc in $children) {
                    $proc.StandardInput.WriteLine('sample')
                }
                $latest = $start
                $index = 0
                if ($MemoryRows) {
                    $pending = @(Wait-HostSamples)
                }
                foreach ($proc in $children) {
                    if ($MemoryRows) {
                        $task = $pending[$index]
                        $index++
                    } else {
                        $task = $proc.StandardOutput.ReadLineAsync()
                    }
                    if (-not $task.Wait(30000) -or $task.Result -notmatch '^[0-9]+$') {
                        throw "Missing personal timestamp rows=$rows step=$step"
                    }
                    $end = [long]$task.Result
                    if ($end -le $start -or $end -gt [Diagnostics.Stopwatch]::GetTimestamp()) {
                        throw 'Invalid host clock'
                    }
                    $latest = [Math]::Max($latest, $end)
                    $readbacks++
                }
                if ($MemoryRows) {
                    Complete-HostUpdate
                }
                if ($step -ge 2) {
                    $samples.Add([long](($latest - $start) * 1000000.0 / $hz))
                }
            }
            if ($samples.Count -ne 20) {
                throw 'Incomplete personal samples'
            }
            $allTimes.AddRange($samples)
            $samples.Sort()
            Write-Host "$label rows=$rows hosts=$Workers n=20 us_p50=$($samples[9]) p95=$($samples[18]) max=$($samples[19])"
        }
        if ($published -ne 66) {
            throw 'Incomplete replacement count'
        }
        if ($readbacks -ne (66 * $Workers) -or $allTimes.Count -ne 60) {
            throw 'Incomplete personal readbacks'
        }
        $allTimes.Sort()
        if ($MemoryRows) {
            Write-Host "$label hosts=$Workers rows=$MemoryRows readbacks=$readbacks n=60 us_p50=$($allTimes[29]) p95=$($allTimes[56]) max=$($allTimes[59])"
        }
        $ok = $true
    } finally {
        $timer.Stop()
        Write-Host "$label published=$published access=$($retries[5]) share=$($retries[32]) lock=$($retries[33])"
        Write-Host "$label end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) success=$ok"
    }
}
function Start-TrialHost {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['KEYINK_TRIAL_DLL'] = $path
    $info.Environment['KEYINK_TRIAL_RELOAD'] = '0'
    $info.Environment['KEYINK_HOST_MEMORY'] = '0'
    if ($MemoryRows) {
        $info.Environment['KEYINK_HOST_MEMORY'] = '1'
    }
    if ($CheckReload) {
        $info.Environment['LOCALAPPDATA'] = $isolated
        $info.Environment['KEYINK_TRIAL_RELOAD'] = '1'
    }
    $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
if ($env:KEYINK_TRIAL_RELOAD -eq '1') {
    [ProbeCheck]::RunReloadHosts($env:KEYINK_TRIAL_DLL)
} else {
    [ProbeCheck]::RunHosts($env:KEYINK_TRIAL_DLL)
}
'@
    foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
        $info.ArgumentList.Add($arg)
    }
    return [Diagnostics.Process]::Start($info)
}
try {
    $phases = @('before','one','four','done')
    if ($CheckReload) {
        [void][IO.Directory]::CreateDirectory($folder)
        $phases = @('before','one','four','manual','personal','reset','scale','survivor','done')
    }
    if ($MemoryRows) {
        $phases = @('before','one','four','manual','personal','reset','scale','survivor','settingsRead','replayed','closed','unloaded','done')
    }
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    Write-Host "HOSTS cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) ram_mib=$([math]::Round($ram / 1MB))"
    foreach ($round in 1..$Rounds) {
        if ($CheckReload) {
            Publish-Preferences $false
        }
        $children = @()
        try {
            foreach ($n in 1..$Workers) {
                $children += Start-TrialHost
            }
            foreach ($phase in $phases) {
                foreach ($proc in $children) {
                    $task = $proc.StandardOutput.ReadLineAsync()
                    if (-not $task.Wait(60000) -or $task.Result -cne $phase) {
                        throw "Host checkpoint failed ($round/$phase)"
                    }
                }
                if ($phase -eq 'done') {
                    break
                }
                if ($MemoryRows) {
                    switch ($phase) {
                        'scale' {
                            Read-HostPoint 'base'
                        }
                        'survivor' {
                            Start-Sleep -Seconds 5
                            Read-HostPoint 'loadedIdle'
                        }
                        'settingsRead' {
                            Read-HostPoint 'settingsRead'
                        }
                        'replayed' {
                            Read-HostPoint 'replayed'
                            Start-Sleep -Seconds 5
                            Read-HostPoint 'beforeClose'
                        }
                        'closed' {
                            Read-HostPoint 'closed'
                        }
                        'unloaded' {
                            Read-HostPoint 'unloaded'
                            Start-Sleep -Seconds 5
                            Read-HostPoint 'idle'
                        }
                    }
                }
                if ($phase -eq 'scale') {
                    foreach ($proc in $children) {
                        $proc.StandardInput.WriteLine('go')
                    }
                    Measure-PersonalScale ($round * 100 + 1)
                    continue
                }
                if ($phase -eq 'personal') {
                    Publish-Personal ($round * 100) $true
                }
                if ($phase -eq 'reset') {
                    Publish-Personal ($round * 100 + 1) $false
                }
                if ($phase -in 'manual','survivor') {
                    Publish-Preferences ($phase -eq 'manual')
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
            if ($CheckReload) {
                Write-Host "P05.08C personal hosts=$Workers each=4 survivor-reset OK"
                Write-Host "P04.05 reload hosts=$Workers each=4 manual/auto/survivor-manual OK"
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
    if ($MemoryRows -and ($memory.points -ne 13 -or $memory.updates -ne 66)) {
        throw 'Incomplete host memory matrix'
    }
    $complete = $true
} finally {
    if ($CheckReload -and (Test-Path -LiteralPath $isolated)) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    $watch.Stop()
    if ($MemoryRows) {
        Write-Host "$trial end=$([DateTimeOffset]::UtcNow.ToString('o')) rows=$MemoryRows points=$($memory.points) updates=$($memory.updates) elapsed_ms=$($watch.ElapsedMilliseconds) success=$complete"
    }
    Write-Host "HOSTS end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds)"
}
