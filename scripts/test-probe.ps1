#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$begin = [DateTimeOffset]::UtcNow
$timer = [System.Diagnostics.Stopwatch]::StartNew()
$exitCode = 1
Write-Output "probe-start=$($begin.ToString('o'))"
try {
    if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString() -ne 'X64') {
        throw 'Requires Windows x64 PowerShell.'
    }
    $dll = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../target/debug/keyink_tsf_probe.dll')).Path
    Add-Type -Path (Join-Path $PSScriptRoot 'ProbeCheck.cs')
    foreach ($cycle in 1..3) {
        [ProbeCheck]::Run($dll)
        Write-Output "probe-cycle=$cycle exports/factory/identity/create/refcount/locks/errors/tsf-activation/free OK"
    }
    $service = [Guid]'3b9a748e-539a-48be-81aa-2d5ee707f520'
    foreach ($profile in 'debug', 'release') {
        $file = Join-Path $PSScriptRoot "../target/$profile/keyink_tsf.dll"
        foreach ($cycle in 1..3) {
            [ProbeCheck]::Run((Resolve-Path -LiteralPath $file).Path, $service)
            Write-Output "P03.04B1 profile=$profile cycle=$cycle lifecycle/pass-through/retry OK"
        }
    }
    $temp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N'))
    $priorLocal = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = Join-Path $temp 'settings-home'
        $settingsDir = Join-Path $env:LOCALAPPDATA 'KeyInk'
        [void][IO.Directory]::CreateDirectory($settingsDir)
        $settingsFile = Join-Path $settingsDir 'settings.json'
        [IO.File]::WriteAllText($settingsFile, '{"version":1,"auto_commit_unique":false,"orientation":"vertical"}')
        foreach ($profile in 'debug', 'release') {
            $folder = Join-Path $temp $profile
            [void][IO.Directory]::CreateDirectory($folder)
            $copy = Join-Path $folder 'keyink_tsf.dll'
            Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../target/$profile/keyink_tsf.dll") -Destination $copy
            $baseFile = Join-Path $folder 'keyink-base.snapshot'
            $activeFile = Join-Path $folder 'keyink.snapshot'
            function Assert-TrialCheck([string]$expected, [string]$hash) {
                $outcome = 'OK'
                try {
                    $options = @{ Directory = $folder }
                    if ($hash) {
                        $options.ExpectedDllSha256 = $hash
                    }
                    & (Join-Path $PSScriptRoot 'check-trial.ps1') @options
                } catch {
                    $outcome = $_.Exception.Message
                }
                if ($outcome -ne $expected) {
                    throw "Trial preflight mismatch, expected $expected"
                }
            }
            Assert-TrialCheck 'BASE_INVALID'
            function Write-TestSnapshot([string]$file, [string]$data) {
                $bytes = [Text.Encoding]::UTF8.GetBytes($data)
                $sha = [Security.Cryptography.SHA256]::Create()
                try {
                    [IO.File]::WriteAllBytes($file, ($sha.ComputeHash($bytes) + $bytes))
                } finally {
                    $sha.Dispose()
                }
            }
            [ProbeCheck]::RunAutomatic($copy, $service, '')
            Write-TestSnapshot $baseFile "keyink-v1`nqvlf`t急转`n"
            Assert-TrialCheck 'OK'
            if ($profile -eq 'release') {
                & (Join-Path $PSScriptRoot 'measure-hosts.ps1') -Dll $copy -Rounds 1 -Workers 2 -CheckReload
                foreach ($size in 2, 1000, 10000, 100000, 100000) {
                    & (Join-Path $PSScriptRoot 'measure-hosts.ps1') -Dll $copy -Rounds 1 -Workers 2 -CheckReload -MemoryRows $size
                }
                foreach ($hostCount in 1, 4, 8) {
                    foreach ($size in 2, 100000) {
                        & (Join-Path $PSScriptRoot 'measure-hosts.ps1') -Dll $copy -Rounds 1 -Workers $hostCount -CheckReload -MemoryRows $size
                    }
                }
            }
            # Keep the old processors alive while later activations see different files.
            [ProbeCheck]::RunProcessors($copy, [Action[int]]{
                param($step)
                switch ($step) {
                    1 {
                        Write-TestSnapshot $activeFile "keyink-v1`nqvlf`t键墨`n"
                    }
                    2 {
                        $invalid = [IO.File]::ReadAllBytes($activeFile)
                        $invalid[0] = $invalid[0] -bxor 1
                        [IO.File]::WriteAllBytes($activeFile, $invalid)
                    }
                    3 {
                        Remove-Item -LiteralPath $baseFile
                    }
                }
            })
            Remove-Item -LiteralPath $activeFile
            Write-TestSnapshot $baseFile "keyink-v1`nqvlf`t急转`n"
            $savedSettings = [IO.File]::ReadAllText($settingsFile)
            Write-TestSnapshot $baseFile "keyink-v1`naaaa`t甲`t乙`t丙`t丁`t戊`t己`t庚`nqvlf`t急转`n"
            Remove-Item -LiteralPath $settingsFile
            [ProbeCheck]::RunSettings($copy, $service, 1)
            [IO.File]::WriteAllText($settingsFile, '{"settings.version":2,"input.autoCommitUnique":false,"input.fifthKey":"first","candidate.pageSize":4,"candidate.orientation":"vertical","shortcuts.shiftToggle":false,"shortcuts.ctrlPeriod":false,"punctuation.asciiDotAfterDigit":false}')
            [ProbeCheck]::RunSettings($copy, $service, 2)
            $invalid = '{"settings.version":2,"input.autoCommitUnique":false,"candidate.pageSize":0}'
            [IO.File]::WriteAllText($settingsFile, $invalid)
            [ProbeCheck]::RunSettings($copy, $service, 3)
            if ([IO.File]::ReadAllText($settingsFile) -cne $invalid) {
                throw 'Bad settings overwritten'
            }
            [IO.File]::WriteAllText($settingsFile, '{"settings.version":2,"candidate.pageSize":9,"input.fifthKey":"wait","punctuation.chinese":false,"input.rememberLanguagePerApp":false}')
            [ProbeCheck]::RunSettings($copy, $service, 4)
            [IO.File]::WriteAllText($settingsFile, $savedSettings)
            Write-TestSnapshot $baseFile "keyink-v1`nqvlf`t急转`n"
            Write-Output "P04.02 profile=$profile default/custom/invalid/wait OK"
            Write-Output "HOSTS profile=$profile replacement/fallback/unavailable/survivor OK"
            [ProbeCheck]::RunAutomatic($copy, $service, '急转')
            $personalFile = Join-Path $settingsDir 'personal.v1'
            $rules = "keyink-personal-v1`t3`nA`tqvlf`t墨迹`nP`tqvlf`t墨迹`n"
            $ruleBytes = [Text.Encoding]::UTF8.GetBytes($rules)
            $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($ruleBytes))
            [IO.File]::WriteAllText($personalFile, $hash.ToLowerInvariant() + "`n" + $rules)
            [ProbeCheck]::RunAutomatic($copy, $service, '墨迹')
            [IO.File]::WriteAllText($personalFile, 'truncated')
            [ProbeCheck]::RunAutomatic($copy, $service, '急转')
            [IO.File]::Delete($personalFile)
            Write-Output "P05.08A profile=$profile personalized/fallback OK"
            Write-TestSnapshot $activeFile "keyink-v1`nqvlf`t键墨`t急转`n"
            Assert-TrialCheck 'OK' (Get-FileHash -LiteralPath $copy).Hash
            Assert-TrialCheck 'DLL_INVALID' ('0' * 64)
            [ProbeCheck]::RunAutomatic($copy, $service, '键墨')
            $bad = [IO.File]::ReadAllBytes($activeFile)
            $bad[0] = $bad[0] -bxor 1
            [IO.File]::WriteAllBytes($activeFile, $bad)
            Assert-TrialCheck 'ACTIVE_INVALID'
            [ProbeCheck]::RunAutomatic($copy, $service, '急转')
            Write-TestSnapshot $baseFile "keyink-v1`nqvlf`t甲`nqvlf`t乙`n"
            [ProbeCheck]::RunAutomatic($copy, $service, '')
            $oversize = [IO.File]::Create($activeFile)
            try {
                $oversize.SetLength(8MB + 33)
            } finally {
                $oversize.Dispose()
            }
            [ProbeCheck]::RunAutomatic($copy, $service, '')
            [IO.File]::WriteAllBytes($copy, [byte[]](1, 2, 3))
            Assert-TrialCheck 'DLL_INVALID'
            Write-Output "P03.07C profile=$profile missing/base/active/corrupt/invalid-dll OK"
            $target = Join-Path $temp 'first-key'
            $options = @('rustc', '--locked', '--offline', '--manifest-path',
                (Join-Path $PSScriptRoot '../Cargo.toml'), '-p', 'keyink-tsf', '--lib', '--target-dir', $target)
            if ($profile -eq 'release') {
                $options += '--release'
            }
            & cargo @options -- --cfg keyink_test_gate
            if ($LASTEXITCODE -ne 0) {
                throw "First-key test build failed ($profile)"
            }
            $gated = Join-Path $target $profile
            Write-TestSnapshot (Join-Path $gated 'keyink-base.snapshot') "keyink-v1`nqvlf`t键墨`nvlf`t尾`n"
            [ProbeCheck]::RunFirstKey((Join-Path $gated 'keyink_tsf.dll'), $service)
            try {
                [IO.File]::WriteAllText($settingsFile, '{"settings.version":2}')
                [ProbeCheck]::RunSettings((Join-Path $gated 'keyink_tsf.dll'), $service, 5)
                Write-Output "P05.08B profile=$profile pinned/next/corrupt/stale/reset OK"
                Write-Output "P04.05 profile=$profile reload pinned/next/invalid/queued/recovery/language OK"
            } finally {
                [IO.File]::Delete($personalFile)
                [IO.File]::WriteAllText($settingsFile, $savedSettings)
            }
            & (Join-Path $PSScriptRoot 'test-loader-lifetime.ps1') -Dll (Join-Path $gated 'keyink_tsf.dll') -Build $profile
            Write-Output "P03.07E profile=$profile pending/boundary/suffix/complete OK"
            Write-Output "P03.07A profile=$profile missing/base/active/digest-fallback/malformed/oversize OK"
        }
    } finally {
        $env:LOCALAPPDATA = $priorLocal
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force
        }
    }
    # Only the short-lived child exits at the checkpoint. Never terminate an
    # existing host. The second process must load the same DLL from scratch.
    foreach ($profile in 'debug', 'release') {
        foreach ($mode in 'pending', 'fresh') {
            $info = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
            $info.UseShellExecute = $false
            $info.WorkingDirectory = $PSScriptRoot
            $info.RedirectStandardOutput = $true
            $info.Environment['KEYINK_TEST_PROFILE'] = $profile
            $info.Environment['KEYINK_TEST_MODE'] = $mode
            $child = @'
$ErrorActionPreference = 'Stop'
Add-Type -Path ./ProbeCheck.cs
$dll = (Resolve-Path -LiteralPath "../target/$env:KEYINK_TEST_PROFILE/keyink_tsf.dll").Path
if ($env:KEYINK_TEST_MODE -eq 'pending') {
    [ProbeCheck]::PendingCheckpoint = [Action]{
        [Console]::WriteLine('pending-visible')
        [Console]::Out.Flush()
        [Environment]::Exit(0)
    }
}
[ProbeCheck]::Run($dll, [Guid]'3b9a748e-539a-48be-81aa-2d5ee707f520')
[Console]::WriteLine('fresh-unloaded')
'@
            foreach ($arg in '-STA', '-NoProfile', '-NonInteractive', '-Command', $child) {
                $info.ArgumentList.Add($arg)
            }
            $proc = [Diagnostics.Process]::Start($info)
            try {
                $output = $proc.StandardOutput.ReadToEndAsync()
                if (-not $proc.WaitForExit(60000)) {
                    $proc.Kill($true)
                    throw "Child host timed out ($profile/$mode)"
                }
                $lines = $output.GetAwaiter().GetResult().Trim() -split '\r?\n'
                $expected = if ($mode -eq 'pending') { 'pending-visible' } else { 'fresh-unloaded' }
                if ($proc.ExitCode -ne 0 -or $lines[-1] -ne $expected) {
                    throw "Child host checkpoint failed ($profile/$mode)"
                }
                Write-Output "P03.06B profile=$profile mode=$mode checkpoint=$expected OK"
            } finally {
                $proc.Dispose()
            }
        }
    }
    $exitCode = 0
}
finally {
    $timer.Stop()
    Write-Output "probe-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) exit=$exitCode"
}
