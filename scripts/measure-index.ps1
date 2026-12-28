#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Source)
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$owned = $false
$dir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
Write-Output "INDEX start=$([DateTimeOffset]::UtcNow.ToString('o'))"
function Read-Checkpoint($proc) {
    $task = $proc.StandardOutput.ReadLineAsync()
    if (-not $task.Wait(15000)) {
        throw 'Checkpoint timeout'
    }
    return $task.Result
}
function Measure-Load($mode, $path) {
    $info = [Diagnostics.ProcessStartInfo]::new($exe)
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.ArgumentList.Add($mode)
    $info.ArgumentList.Add($path)
    $proc = [Diagnostics.Process]::Start($info)
    try {
        if ((Read-Checkpoint $proc) -ne 'START') {
            throw 'No start checkpoint'
        }
        $proc.Refresh()
        $privateBefore = $proc.PrivateMemorySize64
        $workingBefore = $proc.WorkingSet64
        $proc.StandardInput.WriteLine('go')
        if ((Read-Checkpoint $proc) -notmatch '^LOAD (\d+)$') {
            throw 'No load checkpoint'
        }
        $load = [long]$Matches[1]
        $proc.Refresh()
        $privateDelta = $proc.PrivateMemorySize64 - $privateBefore
        $workingDelta = $proc.WorkingSet64 - $workingBefore
        $proc.StandardInput.WriteLine('go')
        if ((Read-Checkpoint $proc) -notmatch '^QUERY (\d+)$') {
            throw 'No query checkpoint'
        }
        if (-not $proc.WaitForExit(15000) -or $proc.ExitCode -ne 0) {
            throw 'Child failed'
        }
        [pscustomobject]@{
            mode = $mode
            load_us = $load
            query_ns = [long]$Matches[1]
            private_kib = $privateDelta / 1KB
            working_kib = $workingDelta / 1KB
        }
    } finally {
        if (-not $proc.HasExited) {
            $proc.Kill($true)
            $proc.WaitForExit()
        }
        $proc.Dispose()
    }
}
try {
    if (-not $IsWindows) {
        throw 'Requires Windows'
    }
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    Write-Output "INDEX cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) ram_mib=$([math]::Round($ram / 1MB))"
    cargo build --locked --release -p keyink-dict --bin keyink-pack --example index_trial
    if ($LASTEXITCODE -ne 0) {
        throw 'Build failed'
    }
    $exe = (Resolve-Path 'target/release/examples/index_trial.exe').Path
    & ./target/release/keyink-pack.exe $Source $dir
    if ($LASTEXITCODE -ne 0) {
        throw 'Pack failed'
    }
    $owned = $true
    $paths = @{ text = Join-Path $dir 'keyink-base.snapshot'; index = Join-Path $dir 'trial.bin' }
    $paths.lazy = $paths.text
    & $exe build $paths.text $paths.index
    if ($LASTEXITCODE -ne 0) {
        throw 'Comparison failed'
    }
    Write-Output "INDEX bytes text=$((Get-Item $paths.text).Length) index=$((Get-Item $paths.index).Length)"
    $rows = foreach ($n in 1..20) {
        $order = switch ($n % 6) {
            0 { 'text','lazy','index' }
            1 { 'index','lazy','text' }
            2 { 'lazy','text','index' }
            3 { 'index','text','lazy' }
            4 { 'text','index','lazy' }
            5 { 'lazy','index','text' }
        }
        foreach ($mode in $order) {
            $sample = Measure-Load $mode $paths[$mode]
            Write-Host "INDEX run=$n $sample"
            $sample
        }
    }
    foreach ($mode in 'text','lazy','index') {
        foreach ($metric in 'load_us','query_ns','private_kib','working_kib') {
            $v = @($rows | Where-Object mode -eq $mode | ForEach-Object { $_.$metric } | Sort-Object)
            if ($v.Count -ne 20) {
                throw 'Missing samples'
            }
            Write-Output "INDEX $mode $metric p50=$($v[9]) p95=$($v[18]) p99=max=$($v[19])"
        }
    }
} finally {
    if ($owned -and (Test-Path -LiteralPath $dir)) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
    $clock.Stop()
    Write-Output "INDEX end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($clock.ElapsedMilliseconds)"
}
