#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Source)
$ErrorActionPreference = 'Stop'
$timer = [Diagnostics.Stopwatch]::StartNew()
Write-Host "P03.04B2d start=$([DateTime]::UtcNow.ToString('o'))"
$dir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
try {
    if (-not $IsWindows -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
        throw 'Windows x64 PowerShell STA required'
    }
    [void][IO.Directory]::CreateDirectory($dir)
    $sourcePath = (Resolve-Path -LiteralPath $Source).Path
    $hash = 'f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a'
    if ((Get-FileHash -LiteralPath $sourcePath).Hash -ne $hash) {
        throw 'Expected pinned public source'
    }
    cargo run --locked --release -p keyink-dict --example replay -- $sourcePath $dir
    if ($LASTEXITCODE -ne 0) {
        throw 'Snapshot compilation failed'
    }
    Add-Type -Path (Join-Path $PSScriptRoot 'ProbeCheck.cs')
    $id = [Guid]'3b9a748e-539a-48be-81aa-2d5ee707f520'
    foreach ($profile in 'debug', 'release') {
        $cargoProfile = $profile.Replace('debug','dev')
        cargo build --locked -p keyink-tsf --profile $cargoProfile --target-dir target
        if ($LASTEXITCODE -ne 0) {
            throw 'DLL build failed'
        }
        $dll = (Resolve-Path -LiteralPath "target/$profile/keyink_tsf.dll").Path
        $copy = Join-Path $dir "keyink-$profile.dll"
        Copy-Item -LiteralPath $dll -Destination $copy
        [ProbeCheck]::RunAutomatic($copy, $id, '键墨')
        $active = Join-Path $dir 'keyink.snapshot'
        $saved = [IO.File]::ReadAllBytes($active)
        try {
            [IO.File]::WriteAllBytes($active, [byte[]](0, 1, 2))
            [ProbeCheck]::RunAutomatic($copy, $id, '急转')
            Remove-Item -LiteralPath $active
            [ProbeCheck]::RunAutomatic($copy, $id, '急转')
        } finally {
            [IO.File]::WriteAllBytes($active, $saved)
        }
        Write-Host "P03.07A profile=$profile full automatic active/truncated/removed OK"
        foreach ($stage in 'base', 'enabled', 'restored') {
            $bytes = [IO.File]::ReadAllBytes((Join-Path $dir $stage))
            Write-Host "P03.04B2d profile=$profile stage=$stage bytes=$($bytes.Length)"
            [ProbeCheck]::RunSnapshot($dll, $id, $bytes, ($stage -eq 'enabled'))
        }
    }
    if ((Get-FileHash -LiteralPath $sourcePath).Hash -ne $hash) {
        throw 'Source changed'
    }
    Write-Host 'P03.04B2d source unchanged OK'
} finally {
    if (Test-Path -LiteralPath $dir) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
    Write-Host "P03.04B2d end=$([DateTime]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds)"
}
