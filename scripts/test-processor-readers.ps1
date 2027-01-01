#Requires -Version 7.0
param([ValidateSet('paired','handoff')][string]$Variant)
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$folder = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$ok = $false
$groups = 0
Write-Host "PROCESSORS variant=$Variant start=$([DateTimeOffset]::UtcNow.ToString('o')) expected_minutes=3-7"
try {
    [void][IO.Directory]::CreateDirectory($folder)
    $copy = Join-Path $folder 'keyink_tsf.dll'
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../target/release/keyink_tsf.dll') -Destination $copy
    $baseFile = Join-Path $folder 'keyink-base.snapshot'
    $bytes = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nqvlf`t急转`n")
    $hash = [Security.Cryptography.SHA256]::HashData($bytes)
    [IO.File]::WriteAllBytes($baseFile, ($hash + $bytes))
    & (Join-Path $PSScriptRoot 'check-trial.ps1') -Directory $folder
    $order = @('shared', 'early', 'late', 'stop')
    if ($env:GITHUB_EVENT_NAME -eq 'push') {
        [array]::Reverse($order)
    }
    foreach ($rows in 1000, 100000) {
        foreach ($case in $order) {
            & (Join-Path $PSScriptRoot 'measure-stream.ps1') -Dll $copy -Workers 1 -Rows $rows -Sample -Factor C -Processors $case -Variant $Variant
            $groups++
        }
    }
    if ($groups -ne 8) {
        throw 'Processor matrix incomplete'
    }
    $ok = $true
} finally {
    if (Test-Path -LiteralPath $folder) {
        Remove-Item -LiteralPath $folder -Force -Recurse
    }
    $clock.Stop()
    Write-Host "PROCESSORS end=$([DateTimeOffset]::UtcNow.ToString('o')) groups=$groups elapsed_ms=$($clock.ElapsedMilliseconds) success=$ok"
}
