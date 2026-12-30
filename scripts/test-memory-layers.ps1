# P05.12H. One blocked child per trial, no registration or real dictionaries.
param([switch]$Compare, [switch]$Lifetime, [switch]$Parser, [switch]$Distribution, [switch]$Contiguous, [ValidateSet('added','mixed')][string]$Buffered, [ValidateSet('spread','cluster')][string]$Ratio)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$clock = [Diagnostics.Stopwatch]::StartNew()
$estimate = '30-180'
if ($Distribution) {
    $estimate = '240-540'
}
if ($Buffered) {
    $estimate = '300-600'
}
if ($Ratio) {
    $estimate = '240-600'
}
Write-Host "layers start=$([DateTimeOffset]::UtcNow.ToString('o')) compare=$Compare lifetime=$Lifetime parser=$Parser distribution=$Distribution contiguous=$Contiguous buffered=$Buffered ratio=$Ratio expected_seconds=$estimate"
$stages = ('warm baseline base_read base_rows base_index base_only extra_read package extra_index lower ' +
    'read parsed overlay retained one batch single read parsed overlay retained new_only released settled').Split(' ')
function Invoke-LayerChild([string]$Mode, [int]$Rows, [int]$Round, [string]$Folder, [string]$Shape = '') {
    $child = [Diagnostics.Process]::new()
    $info = $child.StartInfo
    $info.FileName = $binary
    $info.WorkingDirectory = $Folder
    $info.Arguments = "$Mode $Rows"
    if ($Mode -eq 'distribution') {
        if ($Buffered -eq 'mixed') {
            $info.Arguments = "$Mode $Rows mixed-$Shape"
        } else {
            $info.Arguments = "$Mode $Rows $Shape"
        }
    }
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $started = $false
    try {
        $started = $child.Start()
        if (!$started) {
            throw 'start'
        }
        if ($Mode -notin 'seed','distribution') {
            $i = 0
            $sequence = $stages
            $required = 24
            if ($Mode -in 'K0','K1','K2','K3','M1','N1') {
                $sequence = 'warm input first released timing settled'.Split(' ')
                $required = 6
            }
            if ($Mode -in 'hold','early') {
                $sequence = 'warm baseline read rows decision body encoded checked strings payload released settled'.Split(' ')
                $required = 12
            }
            foreach ($stage in $sequence) {
                $lineTask = $child.StandardOutput.ReadLineAsync()
                if (!$lineTask.Wait(60000) -or $lineTask.Result -notmatch "^$stage ([0-9]+) ([0-9]+) ([0-9]+)$") {
                    throw "protocol $i"
                }
                $child.Refresh()
                $commit = $child.PrivateMemorySize64
                $ws = $child.WorkingSet64
                $peak = $child.PeakWorkingSet64
                if ($commit -le 0 -or $ws -le 0 -or $peak -lt $ws) {
                    throw 'counters'
                }
                $label = switch ($Mode) {
                    'measure' { 'H' }
                    'borrow' { 'IA' }
                    'hold' { 'JA' }
                    'early' { 'JB' }
                    'copy' { 'JC' }
                    'consume' { 'IB' }
                    { $_ -in 'K0','K1','K2','K3','M1','N1' } { $Mode }
                    default { throw 'mode' }
                }
                if ($Distribution) {
                    if ($stage -eq 'timing' -and ([long]$Matches[2] -le 0 -or [long]$Matches[3] -lt [long]$Matches[2])) {
                        throw 'timing'
                    }
                    $label = "$series $Shape $Mode"
                }
                Write-Host "$label $Rows $Round $i $($lineTask.Result) $commit $ws $peak"
                $child.StandardInput.WriteLine('ok')
                $child.StandardInput.Flush()
                $i++
            }
            if ($i -ne $required) {
                throw 'count'
            }
        }
        $child.StandardInput.Close()
        if (!$child.WaitForExit(30000) -or $child.ExitCode -ne 0 -or $child.StandardOutput.ReadToEnd().Length -ne 0) {
            throw 'exit'
        }
    } finally {
        if ($started -and !$child.HasExited) {
            $child.Kill($true)
            $child.WaitForExit()
        }
        $child.Dispose()
    }
}

$success = $false
try {
    $binary = (Resolve-Path (Join-Path $PSScriptRoot '../target/release/examples/memory_layers.exe')).Path
    $series = 'L'
    $candidate = 'K2'
    if ($Contiguous) {
        if (!$Distribution) {
            throw 'distribution required'
        }
        $series = 'M'
        $candidate = 'M1'
    }
    $requiredProcesses = 84
    if ($Buffered) {
        if (!$Distribution -or $Contiguous) {
            throw 'invalid buffered options'
        }
        $series = "N-$Buffered"
        $requiredProcesses = 126
    }
    $sizes = 1000,10000,100000
    $shapes = '1','2','5','10','20','hot','tail'
    $rounds = 1,2
    if ($Ratio) {
        if (!$Buffered) {
            throw 'tag selection required'
        }
        $series = "O-$Buffered"
        $sizes = @(100000)
        $shapes = foreach ($percent in 0,1,5,10,20,30,50,70,90) {
            "$Ratio-$percent"
        }
        $rounds = 1,2,3
        $requiredProcesses = 81
    }
    $measured = 0
    foreach ($rows in $sizes) {
        if ($Distribution) {
            if ($Parser -or $Lifetime -or $Compare) {
                throw 'conflicting trials'
            }
            foreach ($shape in $shapes) {
                $folder = [IO.Directory]::CreateTempSubdirectory('keyink-distribution-').FullName
                try {
                    Invoke-LayerChild distribution $rows 0 $folder $shape
                    foreach ($round in $rounds) {
                        $order = if ($round -eq 1) {
                            'K1',$candidate
                        } else {
                            $candidate,'K1'
                        }
                        if ($Buffered) {
                            $order = if ($round -eq 1) {
                                'K1','M1','N1'
                            } else {
                                'N1','M1','K1'
                            }
                        }
                        if ($Ratio) {
                            $order = switch ($round) {
                                1 { 'K1','M1','N1' }
                                2 { 'M1','N1','K1' }
                                3 { 'N1','K1','M1' }
                                default { throw 'order' }
                            }
                        }
                        foreach ($variant in $order) {
                            Invoke-LayerChild $variant $rows $round $folder $shape
                            $measured++
                        }
                    }
                } finally {
                    [IO.Directory]::Delete($folder, $true)
                }
            }
            continue
        }
        $folder = [IO.Directory]::CreateTempSubdirectory('keyink-layers-').FullName
        try {
            Invoke-LayerChild seed $rows 0 $folder
            if (($Lifetime -and $Compare) -or ($Parser -and ($Lifetime -or $Compare))) {
                throw 'conflicting trials'
            }
            if ($Parser) {
                foreach ($variant in 'K0','K1','K2','K3') {
                    Invoke-LayerChild $variant $rows 1 $folder
                }
                foreach ($variant in 'K3','K2','K1','K0') {
                    Invoke-LayerChild $variant $rows 2 $folder
                }
            } elseif ($Lifetime) {
                Invoke-LayerChild hold $rows 1 $folder
                Invoke-LayerChild early $rows 1 $folder
                Invoke-LayerChild early $rows 2 $folder
                Invoke-LayerChild hold $rows 2 $folder
                foreach ($round in 1,2) {
                    Invoke-LayerChild copy $rows $round $folder
                }
            } elseif ($Compare) {
                Invoke-LayerChild borrow $rows 1 $folder
                Invoke-LayerChild consume $rows 1 $folder
                Invoke-LayerChild consume $rows 2 $folder
                Invoke-LayerChild borrow $rows 2 $folder
            } else {
                foreach ($round in 1,2) {
                    Invoke-LayerChild measure $rows $round $folder
                }
            }
        } finally {
            [IO.Directory]::Delete($folder, $true)
        }
    }
    if ($Distribution -and $measured -ne $requiredProcesses) {
        throw 'matrix'
    }
    $success = $true
} catch {
    Write-Host "layers failed line=$($_.InvocationInfo.ScriptLineNumber)"
    exit 1
} finally {
    Write-Host "layers end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($clock.ElapsedMilliseconds) success=$success"
}
