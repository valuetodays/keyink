#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Dll,
    [ValidateRange(1, 10)][int]$Rounds = 3,
    [ValidateRange(1, 4)][int]$Workers = 4,
    [switch]$CheckReload
)
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$path = (Resolve-Path -LiteralPath $Dll).Path
Write-Host "HOSTS start=$([DateTimeOffset]::UtcNow.ToString('o')) rounds=$Rounds workers=$Workers"
$isolated = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$folder = Join-Path $isolated 'KeyInk'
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
function Start-TrialHost {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['KEYINK_TRIAL_DLL'] = $path
    $info.Environment['KEYINK_TRIAL_RELOAD'] = '0'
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
        $phases = @('before','one','four','manual','personal','reset','survivor','done')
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
                if ($phase -eq 'personal') {
                    Publish-Personal ($round * 2) $true
                }
                if ($phase -eq 'reset') {
                    Publish-Personal ($round * 2 + 1) $false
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
} finally {
    if ($CheckReload -and (Test-Path -LiteralPath $isolated)) {
        Remove-Item -LiteralPath $isolated -Force -Recurse
    }
    $watch.Stop()
    Write-Host "HOSTS end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds)"
}
