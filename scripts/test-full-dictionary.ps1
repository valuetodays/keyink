#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Source, [switch]$MeasureRegistered, [switch]$MeasureCache, [switch]$MeasureHosts)
$ErrorActionPreference = 'Stop'
$timer = [Diagnostics.Stopwatch]::StartNew()
Write-Host "P03.04B2d start=$([DateTime]::UtcNow.ToString('o'))"
$dir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$priorLocal = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = Join-Path $dir 'settings-home'
    $settingsDir = Join-Path $env:LOCALAPPDATA 'KeyInk'
    [void][IO.Directory]::CreateDirectory($settingsDir)
    $settingsFile = Join-Path $settingsDir 'settings.json'
    [IO.File]::WriteAllText($settingsFile, '{"version":1,"auto_commit_unique":false,"orientation":"vertical"}')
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
    $prepare = Join-Path $PSScriptRoot 'prepare-trial.ps1'
    $plain = Join-Path $dir 'base only'
    $merged = Join-Path $dir 'with package'
    $package = Join-Path $dir 'sample package'
    [void][IO.Directory]::CreateDirectory($package)
    $entries = Join-Path $package 'entries.tsv'
    [IO.File]::WriteAllText($entries, "code`ttext`tweight`nqvlf`t键墨`t1")
    $digest = (Get-FileHash -LiteralPath $entries).Hash.ToLowerInvariant()
    $manifest = @"
id='trial'
version='1.0.0'
format_version=1
schema='wubi86'
source='test'
license='test'
entries_sha256='$digest'
"@
    [IO.File]::WriteAllText((Join-Path $package 'manifest.toml'), $manifest)
    & $prepare -Source $sourcePath -Destination $plain
    & $prepare -Source $sourcePath -Destination $merged -Packages @($package)
    if ((Test-Path -LiteralPath (Join-Path $plain 'keyink.snapshot')) -or
        (Get-FileHash -LiteralPath (Join-Path $plain 'keyink-base.snapshot')).Hash -ne
        (Get-FileHash -LiteralPath (Join-Path $merged 'keyink-base.snapshot')).Hash) {
        throw 'Base isolation failed'
    }
    [ProbeCheck]::RunAutomatic((Join-Path $plain 'keyink_tsf.dll'), $id, '急转')
    [ProbeCheck]::RunAutomatic((Join-Path $merged 'keyink_tsf.dll'), $id, '键墨')
    if ($MeasureHosts) {
        & (Join-Path $PSScriptRoot 'measure-hosts.ps1') -Dll (Join-Path $plain 'keyink_tsf.dll')
    }
    if ($MeasureCache) {
        $prior = $env:KEYINK_CACHE_TRIAL
        try {
            $env:KEYINK_CACHE_TRIAL = Join-Path $plain 'keyink-base.snapshot'
            $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
            $ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
            Write-Host "CACHE cpu=$($cpu.Name) logical=$([Environment]::ProcessorCount) ram_mib=$([math]::Round($ram / 1MB))"
            $log = cargo test --locked --release -p keyink-tsf --lib -- keys::engine::data::retention::cache_lifetime --exact --nocapture
            $status = $LASTEXITCODE
            $log | Write-Host
            if ($status -ne 0 -or $log -notcontains 'CACHE full cycles=3 OK') {
                throw 'Cache trial failed'
            }
        } finally {
            $env:KEYINK_CACHE_TRIAL = $prior
        }
    }
    if ($MeasureRegistered) {
        & (Join-Path $PSScriptRoot 'measure-trial.ps1') -Snapshot (Join-Path $plain 'keyink-base.snapshot')
    }
    $refused = $false
    try {
        & $prepare -Source $sourcePath -Destination $plain -Packages @($package)
    } catch {
        $refused = $_.Exception.Message -eq 'Select a new directory under an existing parent'
    }
    if (-not $refused) {
        throw 'Existing trial directory must be protected'
    }
    [ProbeCheck]::RunAutomatic((Join-Path $plain 'keyink_tsf.dll'), $id, '急转')
    Write-Host 'P03.07B base/extension/identical-base/no-overwrite/readback OK'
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
            if ($MeasureCache -and $profile -eq 'release' -and $stage -eq 'base') {
                [ProbeCheck]::RunContinuous($dll, $id, $bytes)
                Write-Host 'CACHE continuous=586 readback OK'
            } else {
                [ProbeCheck]::RunSnapshot($dll, $id, $bytes, ($stage -eq 'enabled'))
            }
        }
    }
    if ((Get-FileHash -LiteralPath $sourcePath).Hash -ne $hash) {
        throw 'Source changed'
    }
    Write-Host 'P03.04B2d source unchanged OK'
} finally {
    $env:LOCALAPPDATA = $priorLocal
    if (Test-Path -LiteralPath $dir) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
    Write-Host "P03.04B2d end=$([DateTime]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds)"
}
