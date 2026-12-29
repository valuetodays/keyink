#Requires -Version 7.0
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$root = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$folder = Join-Path $root 'KeyInk'
$current = Join-Path $folder 'settings.json'
$children = [ordered]@{}
$previous = @{}
$checkpoint = @{}
$samples = 0
$ok = $false
Write-Host "P04.07 start=$([DateTimeOffset]::UtcNow.ToString('o')) expected_minutes=4-6"

function Start-LifecycleHost([string]$role) {
    $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $info.UseShellExecute = $false
    $info.WorkingDirectory = $PSScriptRoot
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.Environment['LOCALAPPDATA'] = $root
    $info.Environment['KEYINK_TEST_ROLE'] = $role
    $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs, ./LifecycleCheck.cs
[LifecycleCheck]::Run((Join-Path $env:LOCALAPPDATA 'keyink_tsf.dll'), $env:KEYINK_TEST_ROLE)
'@
    foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
        $info.ArgumentList.Add($arg)
    }
    return [Diagnostics.Process]::Start($info)
}

function Receive-Checkpoint([int]$target) {
    foreach ($role in $children.Keys) {
        $task = $children[$role].StandardOutput.ReadLineAsync()
        if (-not $task.Wait(90000) -or $null -eq $task.Result) {
            throw "Missing checkpoint role=$role n=$target"
        }
        if ($task.Result -cnotmatch "^$role $target ([0-9]+) ([0-9]+)$") {
            throw "Invalid checkpoint role=$role n=$target"
        }
        $checkpoint[$role] = @{
            Work = [Math]::Round(([long]$Matches[1] / 10000.0), 3)
            Pool = [int]$Matches[2]
        }
    }
}

function Write-Sample([int]$target, [int]$rest) {
    foreach ($role in $children.Keys) {
        $proc = $children[$role]
        $proc.Refresh()
        $cpu = $proc.TotalProcessorTime.TotalMilliseconds
        $privateKiB = [long]($proc.PrivateMemorySize64 / 1KB)
        $workingKiB = [long]($proc.WorkingSet64 / 1KB)
        $handles = $proc.HandleCount
        $threads = $proc.Threads.Count
        $ms = $clock.ElapsedMilliseconds
        if ($proc.HasExited -or $threads -lt 1 -or $handles -lt 1 -or $privateKiB -lt 1 -or $workingKiB -lt 1) {
            throw "Invalid process sample role=$role n=$target"
        }
        $delta = 0
        $interval = 0
        if ($previous.ContainsKey($role)) {
            $delta = $cpu - $previous[$role].Cpu
            $interval = $ms - $previous[$role].Time
        }
        $previous[$role] = @{ Cpu = $cpu; Time = $ms }
        $stage = $checkpoint[$role]
        Write-Host ("P04.07 role=$role n=$target rest_s=$rest ms=$ms interval_ms=$interval work_ms=$($stage.Work) " +
            "cpu_ms=$cpu delta_cpu_ms=$delta private_kib=$privateKiB working_kib=$workingKiB " +
            "handles=$handles threads=$threads clr_at_barrier=$($stage.Pool)")
        $script:samples++
    }
}

try {
    if (-not $IsWindows -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
        throw 'Use Windows x64 PowerShell STA'
    }
    [void][IO.Directory]::CreateDirectory($folder)
    $frequency = [Diagnostics.Stopwatch]::Frequency
    if ($frequency -le 0) {
        throw 'Invalid Stopwatch frequency'
    }
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    Write-Host "P04.07 os=$([Environment]::OSVersion.Version) pwsh=$($PSVersionTable.PSVersion) clr=$([Environment]::Version) cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) hz=$frequency"
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../target/release/keyink_tsf.dll') -Destination $root
    $body = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nq`t金`nqvlf`t急转`n")
    [IO.File]::WriteAllBytes((Join-Path $root 'keyink-base.snapshot'), ([Security.Cryptography.SHA256]::HashData($body) + $body))
    $off = '{"settings.version":2,"input.autoCommitUnique":false,"shortcuts.ctrlPeriod":false}'
    [IO.File]::WriteAllText($current, $off)
    foreach ($role in 'idle', 'pool', 'A', 'B') {
        $children[$role] = Start-LifecycleHost $role
    }
    foreach ($target in 0, 20, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000) {
        Receive-Checkpoint $target
        $wait = [Diagnostics.Stopwatch]::StartNew()
        if ($target -eq 0) {
            Start-Sleep -Seconds 30
            Write-Sample 0 30
        } else {
            Write-Sample $target 0
            if ($target -in 100, 500, 1000) {
                foreach ($rest in 5, 30, 60) {
                    $remaining = $rest * 1000 - $wait.ElapsedMilliseconds
                    if ($remaining -gt 0) {
                        Start-Sleep -Milliseconds $remaining
                    }
                    Write-Sample $target $rest
                }
            }
        }
        foreach ($proc in $children.Values) {
            $proc.StandardInput.WriteLine('go')
        }
    }
    if ($samples -ne 84) {
        throw "Incomplete samples=$samples"
    }
    foreach ($proc in $children.Values) {
        if (-not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0 -or $null -ne $proc.StandardOutput.ReadLine()) {
            throw 'Lifecycle host failed or unexpected output'
        }
    }
    $ok = $true
} finally {
    try {
        foreach ($proc in $children.Values) {
            if (-not $proc.HasExited) {
                $proc.Kill($true)
                $proc.WaitForExit()
            }
            $proc.Dispose()
        }
        if (Test-Path -LiteralPath $root) {
            Remove-Item -LiteralPath $root -Recurse -Force
        }
    } catch {
        $ok = $false
        throw
    } finally {
        $clock.Stop()
        Write-Host "P04.07 end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($clock.ElapsedMilliseconds) samples=$samples success=$ok"
    }
}
