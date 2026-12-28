# Research only. Run with PowerShell 7 from the repository root.
param([Parameter(Mandatory)][string]$Source)
$ErrorActionPreference = 'Stop'
$timer = [Diagnostics.Stopwatch]::StartNew()
Write-Host "DICT-09 start=$([DateTime]::UtcNow.ToString('o'))"
$dir = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
$exe = 'target/release/examples/bench_dictionary'
if ($IsWindows) {
    $exe += '.exe'
}

function Measure-KeyInkLookup([string]$Mode, [string]$File) {
    $proc = [Diagnostics.Process]::new()
    $info = $proc.StartInfo
    $info.FileName = (Resolve-Path -LiteralPath $exe).Path
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.ArgumentList.Add($Mode)
    $info.ArgumentList.Add($File)
    $info.Environment['KEYINK_MEASURE_SYNC'] = '1'
    try {
        [void]$proc.Start()
        $ready = $proc.StandardOutput.ReadLine()
        if ($ready -notmatch '^DICT-09 load_us=\d+ keys=99054$') {
            throw 'load failed'
        }
        $proc.Refresh()
        $rss = $proc.WorkingSet64
        $proc.StandardInput.WriteLine('go')
        $result = $proc.StandardOutput.ReadToEnd().Trim()
        $proc.WaitForExit()
        if ($proc.ExitCode -ne 0 -or $rss -le 0 -or $result -notmatch '^DICT-09 candidates=136239 ') {
            throw 'query measurement failed'
        }
        Write-Host "$ready mode=$Mode rss_bytes=$rss $result"
    } finally {
        $proc.Dispose()
    }
}

try {
    $Source = (Resolve-Path -LiteralPath $Source).Path
    $expected = 'f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a'
    if ((Get-FileHash -LiteralPath $Source).Hash -ne $expected) {
        throw 'only the pinned public table is supported'
    }
    cargo build --locked --release -p keyink-core --example bench_dictionary --target-dir target
    if ($LASTEXITCODE -ne 0) {
        throw 'build failed'
    }
    [void][IO.Directory]::CreateDirectory($dir)
    $cache = Join-Path $dir 'snapshot.tsv'
    $rebuilt = Join-Path $dir 'recovered.tsv'
    & $exe save $Source $cache
    if ($LASTEXITCODE -ne 0) {
        throw 'cache verification failed'
    }
    $digest = (Get-FileHash -LiteralPath $cache).Hash
    Write-Host "DICT-09 cache_bytes=$((Get-Item -LiteralPath $cache).Length)"
    foreach ($round in 1..3) {
        Measure-KeyInkLookup tree $Source
        Measure-KeyInkLookup flat $cache
    }
    $bytes = [IO.File]::ReadAllBytes($cache)
    $bytes[0] = $bytes[0] -bxor 1
    [IO.File]::WriteAllBytes($cache, $bytes)
    if ((Get-FileHash -LiteralPath $cache).Hash -eq $digest) {
        throw 'corruption not detected'
    }
    & $exe save $Source $rebuilt
    if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $rebuilt).Hash -ne $digest) {
        throw 'rebuild failed'
    }
    if ((Get-FileHash -LiteralPath $Source).Hash -ne $expected) {
        throw 'source changed'
    }
    Write-Host 'DICT-09 corruption detected, rebuild and source verified'
} finally {
    if (Test-Path -LiteralPath $dir) {
        Remove-Item -Recurse -Force -LiteralPath $dir
    }
    Write-Host "DICT-09 end=$([DateTime]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds)"
}
