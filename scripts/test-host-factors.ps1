#Requires -Version 7.0
param([Parameter(Mandatory)][ValidateSet(1, 8)][int]$Workers)
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$folder = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$ok = $false
$groups = 0
Write-Host "FACTORS start=$([DateTimeOffset]::UtcNow.ToString('o')) expected_minutes=5-10"
try {
    [void][IO.Directory]::CreateDirectory($folder)
    $copy = Join-Path $folder 'keyink_tsf.dll'
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../target/release/keyink_tsf.dll') -Destination $copy
    $baseFile = Join-Path $folder 'keyink-base.snapshot'
    $bytes = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nqvlf`t急转`n")
    $hash = [Security.Cryptography.SHA256]::HashData($bytes)
    [IO.File]::WriteAllBytes($baseFile, ($hash + $bytes))
    & (Join-Path $PSScriptRoot 'check-trial.ps1') -Directory $folder
    $order = @('A', 'B', 'C', 'D')
    if ($env:GITHUB_EVENT_NAME -eq 'push') {
        [array]::Reverse($order)
    }
    foreach ($group in $order) {
        & (Join-Path $PSScriptRoot 'measure-stream.ps1') -Dll $copy -Workers $Workers -Rows 100000 -Sample -Factor $group
        $groups++
    }
    if ($groups -ne 4) {
        throw 'Factor groups missing'
    }
    $ok = $true
} finally {
    if (Test-Path -LiteralPath $folder) {
        Remove-Item -LiteralPath $folder -Force -Recurse
    }
    $clock.Stop()
    Write-Host "FACTORS end=$([DateTimeOffset]::UtcNow.ToString('o')) groups=$groups elapsed_ms=$($clock.ElapsedMilliseconds) success=$ok"
}
