#Requires -Version 7.0
[CmdletBinding(DefaultParameterSetName='Files')]
param(
    [Parameter(Mandatory, ParameterSetName='Files')][string]$Directory,
    [Parameter(ParameterSetName='Files')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ExpectedDllSha256,
    [Parameter(Mandatory, ParameterSetName='Registry')][switch]$RegistrationOnly
)
$ErrorActionPreference = 'Stop'

function Test-TrialFile([string]$path) {
    $flags = [IO.File]::GetAttributes($path)
    return ($flags -band ([IO.FileAttributes]::ReparsePoint -bor [IO.FileAttributes]::Directory)) -eq 0
}

function Test-TrialSnapshot([string]$path) {
    if (-not (Test-TrialFile $path)) {
        return $false
    }
    $stream = [IO.File]::OpenRead($path)
    try {
        if ($stream.Length -lt 46 -or $stream.Length -gt (8MB + 32)) {
            return $false
        }
        $reader = [IO.BinaryReader]::new($stream)
        $stored = $reader.ReadBytes(32)
        $body = $reader.ReadBytes([int]$stream.Length - 32)
        if ($body.Length + 32 -ne $stream.Length -or $body[-1] -ne 10) {
            return $false
        }
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            $actual = $sha.ComputeHash($body)
            if ([Convert]::ToBase64String($stored) -cne [Convert]::ToBase64String($actual)) {
                return $false
            }
        } finally {
            $sha.Dispose()
        }
        $text = [Text.UTF8Encoding]::new($false, $true).GetString($body)
        return $text.StartsWith("keyink-v1`n", [StringComparison]::Ordinal)
    } finally {
        $stream.Dispose()
    }
}

$timer = [Diagnostics.Stopwatch]::StartNew()
$result = 1
Write-Output "trial-check-start=$([DateTimeOffset]::UtcNow.ToString('o'))"
try {
    if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString() -ne 'X64') {
        throw 'WINDOWS_X64_REQUIRED'
    }
    $id = '{3B9A748E-539A-48BE-81AA-2D5EE707F520}'
    foreach ($root in [Microsoft.Win32.Registry]::LocalMachine, [Microsoft.Win32.Registry]::CurrentUser) {
        foreach ($name in "SOFTWARE\Classes\CLSID\$id", "SOFTWARE\Microsoft\CTF\TIP\$id") {
            try {
                $key = $root.OpenSubKey($name, $false)
            } catch {
                throw 'REGISTRY_UNREADABLE'
            }
            if ($null -ne $key) {
                $key.Dispose()
                throw 'REGISTRATION_EXISTS'
            }
        }
    }
    if (-not $RegistrationOnly) {
        try {
            $dir = (Resolve-Path -LiteralPath $Directory).ProviderPath
            $drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($dir))
            if ($drive.DriveType -ne [IO.DriveType]::Fixed -or
                ([IO.File]::GetAttributes($dir) -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Unsupported location'
            }
        } catch {
            throw 'DIRECTORY_INVALID'
        }
        try {
            $dll = Join-Path $dir 'keyink_tsf.dll'
            if (-not (Test-TrialFile $dll)) {
                throw 'Invalid file'
            }
            $file = [IO.File]::OpenRead($dll)
            try {
                $pe = [System.Reflection.PortableExecutable.PEReader]::new($file)
                try {
                    $headers = $pe.PEHeaders
                    if (-not $headers.IsDll -or [int]$headers.CoffHeader.Machine -ne 0x8664 -or
                        [int]$headers.PEHeader.Magic -ne 0x20b) {
                        throw 'Unexpected image'
                    }
                } finally {
                    $pe.Dispose()
                }
            } finally {
                $file.Dispose()
            }
            if ($ExpectedDllSha256 -and (Get-FileHash -LiteralPath $dll).Hash -ne $ExpectedDllSha256) {
                throw 'Digest mismatch'
            }
        } catch {
            throw 'DLL_INVALID'
        }
        try {
            if (-not (Test-TrialSnapshot (Join-Path $dir 'keyink-base.snapshot'))) {
                throw 'Bad base'
            }
        } catch {
            throw 'BASE_INVALID'
        }
        try {
            $active = Join-Path $dir 'keyink.snapshot'
            if ((Test-Path -LiteralPath $active) -and -not (Test-TrialSnapshot $active)) {
                throw 'Bad active'
            }
        } catch {
            throw 'ACTIVE_INVALID'
        }
    }
    $result = 0
} finally {
    $timer.Stop()
    Write-Output "trial-check-end=$([DateTimeOffset]::UtcNow.ToString('o')) elapsed_ms=$($timer.ElapsedMilliseconds) exit=$result"
}
