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
    $result = 0
}
finally {
    Pop-Location
    $watch.Stop()
    Write-Output "registration-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($watch.ElapsedMilliseconds) exit=$result"
}
