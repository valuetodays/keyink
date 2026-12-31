#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$folder = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$ok = $false
$groups = 0
Write-Host "STREAM-MATRIX start=$([DateTimeOffset]::UtcNow.ToString('o')) expected_minutes=2-6"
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
        foreach ($size in 1000, 100000) {
            & (Join-Path $PSScriptRoot 'measure-stream.ps1') -Dll $copy -Workers $hostCount -Rows $size
            $groups++
        }
    }
    if ($groups -ne 8) {
        throw 'Incomplete stream matrix'
    }
    $ok = $true
} finally {
    if (Test-Path -LiteralPath $folder) {
        Remove-Item -LiteralPath $folder -Force -Recurse
    }
    $clock.Stop()
    Write-Host "STREAM-MATRIX end=$([DateTimeOffset]::UtcNow.ToString('o')) groups=$groups elapsed_ms=$($clock.ElapsedMilliseconds) success=$ok"
}
