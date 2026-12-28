#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$watch = [Diagnostics.Stopwatch]::StartNew()
$result = 1
Write-Output "registration-start=$([DateTimeOffset]::UtcNow.ToString('o'))"
Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:KEYINK_RUNNER_ENVIRONMENT -ne 'github-hosted') {
        throw 'Only run on disposable Windows CI.'
    }
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        throw 'Missing VS x64 tools.'
    }
    $env:KEYINK_VCVARS = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
    & cmd.exe /d /c 'call "%KEYINK_VCVARS%" && cl /nologo /std:c++17 /EHsc /W4 /WX /Fo:target\registration.obj /Fe:target\registration.exe scripts\registration.cpp ole32.lib oleaut32.lib advapi32.lib uuid.lib'
    if ($LASTEXITCODE -ne 0) {
        throw 'Registration harness build failed.'
    }
    & .\target\registration.exe
    if ($LASTEXITCODE -ne 0) {
        throw 'Registration integration test failed.'
    }
    & cmd.exe /d /c 'call "%KEYINK_VCVARS%" && cl /nologo /std:c++17 /EHsc /W4 /WX /DKEYINK_PRODUCT /Fo:target\product-registration.obj /Fe:target\product-registration.exe scripts\registration.cpp ole32.lib oleaut32.lib advapi32.lib uuid.lib'
    if ($LASTEXITCODE -ne 0) {
        throw 'Product registration harness build failed.'
    }
    foreach ($build in 'debug', 'release') {
        & .\target\product-registration.exe $build
        if ($LASTEXITCODE -ne 0) {
            throw "Product registration check failed ($build)."
        }
        & .\target\product-registration.exe verify-absent
        if ($LASTEXITCODE -ne 0) {
            throw "Post-uninstall COM verification failed ($build)."
        }
        Write-Output "P03.06C build=$build COM/TSF/rollback/conflict/cleanup OK"
    }
    # Exercise abrupt exit without unwinding C++ registration guards.
    $prior = $env:KEYINK_TEST_TRANSACTION
    try {
        foreach ($build in 'debug', 'release') {
            foreach ($step in 1..6) {
                $owner = [Guid]::NewGuid().ToString('N')
                $env:KEYINK_TEST_TRANSACTION = $owner
                $program = (Resolve-Path -LiteralPath '.\target\product-registration.exe').Path
                $child = Start-Process -FilePath $program -ArgumentList $build, "interrupt-$step" -NoNewWindow -Wait -PassThru
                if ($child.ExitCode -ne 73) {
                    throw "Missing interruption checkpoint ($build/$step)"
                }
                $detected = $false
                try {
                    & (Join-Path $PSScriptRoot 'check-trial.ps1') -RegistrationOnly
                } catch {
                    $detected = $_.Exception.Message -eq 'REGISTRATION_EXISTS'
                }
                if (-not $detected) {
                    throw 'Preflight missed a partial installation'
                }
                $env:KEYINK_TEST_TRANSACTION = [Guid]::NewGuid().ToString('N')
                $foreign = Start-Process -FilePath $program -ArgumentList $build, 'recover' -NoNewWindow -Wait -PassThru
                if ($foreign.ExitCode -ne 74) {
                    throw "Foreign recovery must refuse ($build/$step)"
                }
                $env:KEYINK_TEST_TRANSACTION = $owner
                $alternate = if ($build -eq 'debug') { 'release' } else { 'debug' }
                $wrongBuild = Start-Process -FilePath $program -ArgumentList $alternate, 'recover' -NoNewWindow -Wait -PassThru
                if ($wrongBuild.ExitCode -ne 74) {
                    throw "Mismatched DLL recovery must refuse ($build/$step)"
                }
                foreach ($attempt in 'recover', 'repeat') {
                    & $program $build $attempt
                    if ($LASTEXITCODE -ne 0) {
                        throw "Recovery failed ($build/$step/$attempt)"
                    }
                }
                & $program verify-absent
                if ($LASTEXITCODE -ne 0) {
                    throw "Residual class ($build/$step)"
                }
                & (Join-Path $PSScriptRoot 'check-trial.ps1') -RegistrationOnly
                Write-Output "P03.07C build=$build step=$step conflict/clean OK"
                Write-Output "P03.06D build=$build step=$step interrupted/foreign-refused/build-refused/recovered/repeated/absent OK"
            }
        }
    } finally {
        $env:KEYINK_TEST_TRANSACTION = $prior
    }
    $fixture = [IO.Path]::GetTempFileName()
    try {
        $data = [Text.Encoding]::UTF8.GetBytes("keyink-v1`nqvlf`t键墨`n")
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            [IO.File]::WriteAllBytes($fixture, ($sha.ComputeHash($data) + $data))
        } finally {
            $sha.Dispose()
        }
        & (Join-Path $PSScriptRoot 'measure-trial.ps1') -Snapshot $fixture -Samples 1
    } finally {
        [IO.File]::Delete($fixture)
    }
    $result = 0
}
finally {
    Pop-Location
    $watch.Stop()
    Write-Output "registration-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) exit=$result"
}
