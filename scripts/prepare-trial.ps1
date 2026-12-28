#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Destination,
    [string[]]$Packages = @()
)
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$result = 1
$stage = $null
Write-Host "P03.07B start=$([DateTimeOffset]::UtcNow.ToString('o'))"
try {
    if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString() -ne 'X64') {
        throw 'Windows x64 PowerShell required'
    }
    $sourcePath = (Resolve-Path -LiteralPath $Source).ProviderPath
    $dirs = @()
    foreach ($package in $Packages) {
        $dirs += (Resolve-Path -LiteralPath $package).ProviderPath
    }
    $final = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
    $parent = [IO.Path]::GetDirectoryName($final)
    if (-not [IO.Directory]::Exists($parent) -or (Test-Path -LiteralPath $final)) {
        throw 'Select a new directory under an existing parent'
    }
    $drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($final))
    if ($drive.DriveType -ne [IO.DriveType]::Fixed) {
        throw 'A fixed local drive is required'
    }
    Push-Location (Join-Path $PSScriptRoot '..')
    try {
        $info = rustc -vV
        if ($LASTEXITCODE -ne 0 -or $info -notcontains 'host: x86_64-pc-windows-msvc') {
            throw 'Requires the Windows x64 MSVC toolchain'
        }
        cargo build --locked --offline --release --target-dir target --target x86_64-pc-windows-msvc -p keyink-dict -p keyink-tsf -p keyink-windows -p keyink-preferences
        if ($LASTEXITCODE -ne 0) {
            throw 'Release build failed'
        }
        $bin = (Resolve-Path -LiteralPath 'target/x86_64-pc-windows-msvc/release').ProviderPath
        $compiler = Join-Path $bin 'keyink-pack.exe'
        $dll = Join-Path $bin 'keyink_tsf.dll'
        $scratch = Join-Path $parent ('.keyink-' + [Guid]::NewGuid().ToString('N'))
        & $compiler $sourcePath $scratch @dirs
        if ($LASTEXITCODE -ne 0) {
            throw 'Snapshot compilation failed'
        }
        $stage = $scratch
        $copy = Join-Path $stage 'keyink_tsf.dll'
        foreach ($tool in 'keyink-settings.exe', 'keyink-preferences.exe') {
            [IO.File]::Copy((Join-Path $bin $tool), (Join-Path $stage $tool), $false)
        }
        [IO.File]::Copy($dll, $copy, $false)
        if ((Get-FileHash -LiteralPath $dll).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw 'DLL verification failed'
        }
        [IO.Directory]::Move($stage, $final)
        $stage = $null
        $result = 0
    } finally {
        Pop-Location
    }
} finally {
    if ($stage) {
        foreach ($name in 'keyink-preferences.exe', 'keyink-settings.exe', 'keyink_tsf.dll', 'keyink-base.snapshot', 'keyink.snapshot') {
            [IO.File]::Delete((Join-Path $stage $name))
        }
        [IO.Directory]::Delete($stage)
    }
    $watch.Stop()
    Write-Host "P03.07B end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) exit=$result"
}
