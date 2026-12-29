#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$folder = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$ok = $false
$groups = 0
Write-Host "SCALING start=$([DateTimeOffset]::UtcNow.ToString('o')) expected_minutes=4-8"
try {
    [void][IO.Directory]::CreateDirectory($folder)
    $copy = Join-Path $folder 'keyink_tsf.dll'
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../target/release/keyink_tsf.dll') -Destination $copy
    $baseFile = Join-Path $folder 'keyink-base.snapshot'
    $bytes = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nqvlf`t急转`n")
    $hash = [Security.Cryptography.SHA256]::HashData($bytes)
    [IO.File]::WriteAllBytes($baseFile, ($hash + $bytes))
    & (Join-Path $PSScriptRoot 'check-trial.ps1') -Directory $folder
    foreach ($hostCount in 1, 2, 4, 8) {
        $sizes = @(2, 100000)
        if ($hostCount -eq 2) {
            $sizes = @(2, 1000, 10000, 100000, 100000)
        }
        foreach ($size in $sizes) {
            & (Join-Path $PSScriptRoot 'measure-hosts.ps1') -Dll $copy -Rounds 1 -Workers $hostCount -CheckReload -MemoryRows $size
            $groups++
        }
    }
    if ($groups -ne 11) {
        throw 'Incomplete scaling matrix'
    }
    $ok = $true
} finally {
    if (Test-Path -LiteralPath $folder) {
        Remove-Item -LiteralPath $folder -Force -Recurse
    }
    $clock.Stop()
    Write-Host "SCALING end=$([DateTimeOffset]::UtcNow.ToString('o')) groups=$groups elapsed_ms=$($clock.ElapsedMilliseconds) success=$ok"
}
