#Requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Snapshot,
    [ValidateRange(1,100)][int]$Samples = 20
)
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$copied = $false
$result = 1
Write-Output "P03.07D start=$([DateTimeOffset]::UtcNow.ToString('o'))"
Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:KEYINK_RUNNER_ENVIRONMENT -ne 'github-hosted') {
        throw 'Disposable Windows CI only'
    }
    $folder = (Resolve-Path -LiteralPath 'target/release').ProviderPath
    $base = Join-Path $folder 'keyink-base.snapshot'
    $exe = (Resolve-Path -LiteralPath 'target/product-registration.exe').ProviderPath
    if (Test-Path -LiteralPath (Join-Path $folder 'keyink.snapshot')) {
        throw 'Unexpected active snapshot'
    }
    [IO.File]::Copy($Snapshot, $base, $false)
    $copied = $true
    & (Join-Path $PSScriptRoot 'check-trial.ps1') -Directory $folder
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $memory = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    Write-Output "P03.07D cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) ram_mib=$([math]::Round($memory / 1MB)) bytes=$((Get-Item $base).Length)"
    $rows = @()
    foreach ($index in 1..$Samples) {
        $output = & $exe release measure
        if ($LASTEXITCODE -ne 0) {
            throw "Registered sample failed $index"
        }
        $measure = @($output | Where-Object { $_ -like 'SAMPLE *' })
        if ($measure.Count -ne 1 -or $measure[0] -notmatch '^SAMPLE (\d+) (\d+) (-?\d+) (-?\d+)$') {
            throw 'Missing or invalid registered sample'
        }
        $rows += [pscustomobject]@{
            activate_us = [long]$Matches[1]
            ready_us = [long]$Matches[2]
            private_delta_kib = [long]$Matches[3]
            working_delta_kib = [long]$Matches[4]
        }
        Write-Output "P03.07D run=$index $($measure[0])"
        & $exe verify-absent
        if ($LASTEXITCODE -ne 0) {
            throw 'Registered sample cleanup failed'
        }
    }
    foreach ($metric in 'activate_us', 'ready_us', 'private_delta_kib', 'working_delta_kib') {
        $values = @($rows | ForEach-Object { $_.$metric } | Sort-Object)
        $stats = foreach ($q in 50,95,99,100) {
            $rank = [int][math]::Ceiling($Samples * $q / 100)
            "p$q=$($values[$rank - 1])"
        }
        Write-Output "P03.07D metric=$metric n=$Samples $($stats -join ' ')"
    }
    $result = 0
} finally {
    if ($copied) {
        [IO.File]::Delete($base)
    }
    Pop-Location
    $clock.Stop()
    Write-Output "P03.07D end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($clock.ElapsedMilliseconds) exit=$result"
}
