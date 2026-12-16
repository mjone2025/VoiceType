#Requires -Version 5.1
# Install the published Windows x64 build for the current user.
[CmdletBinding()]
param([switch]$VerifyOnly)

$ErrorActionPreference = 'Stop'
$version = '0.2.12'
$sha256 = '5e8eaa8155483f44d0e8312d20673b6345a023656f3344b62d36f1d28a3778db'
$url = "https://github.com/mjone2025/VoiceType/releases/download/v$version/VoiceType_$($version)_x64-setup.exe"
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiceType'

function Get-VoiceTypeInstallation {
    if (Test-Path -LiteralPath $uninstallKey) {
        $info = Get-ItemProperty -LiteralPath $uninstallKey
        if ($info.InstallLocation -and $info.DisplayVersion) {
            $exe = Join-Path $info.InstallLocation.Trim('"') 'voicetype.exe'
            if (Test-Path -LiteralPath $exe -PathType Leaf) {
                return $info
            }
        }
    }
}

if (-not $VerifyOnly) {
    if ($env:OS -ne 'Windows_NT' -or
        'AMD64' -notin @($env:PROCESSOR_ARCHITEW6432, $env:PROCESSOR_ARCHITECTURE)) {
        throw 'VoiceType requires Windows x64.'
    }
    $existing = Get-VoiceTypeInstallation
    if ($existing -and [version]$existing.DisplayVersion -ge [version]$version) {
        Write-Output "VoiceType $($existing.DisplayVersion) is already installed."
        return
    }
    if (Get-Process -Name voicetype -ErrorAction SilentlyContinue) {
        throw 'Exit VoiceType from the system tray before installing.'
    }
}

$installer = Join-Path ([IO.Path]::GetTempPath()) ("VoiceType-" + [guid]::NewGuid() + ".exe")
try {
    Invoke-WebRequest -Uri $url -UseBasicParsing -OutFile $installer
    $digest = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash
    if ($digest -ne $sha256) {
        throw 'The download failed SHA-256 verification. Installation stopped.'
    }
    Write-Output "Verified VoiceType $version ($digest)."
    if ($VerifyOnly) { return }

    $setup = Start-Process -FilePath $installer -ArgumentList '/S' -WindowStyle Hidden -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "Installer exited with code $($setup.ExitCode)." }
    $installed = Get-VoiceTypeInstallation
    if (-not $installed -or $installed.DisplayVersion -ne $version) {
        throw 'Could not verify the installed application. Check Windows Settings > Apps.'
    }
    Write-Output "Installed VoiceType $version. Open VoiceType from Start to finish setup."
} finally {
    if (Test-Path -LiteralPath $installer -PathType Leaf) {
        Remove-Item -LiteralPath $installer
    }
}
