[CmdletBinding()]
param(
    [switch]$TestOnly,
    [switch]$CheckOnly,
    [switch]$SkipPrepare,
    [ValidateRange(1,64)][int]$Jobs = 4
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/..").Path
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio/Installer/vswhere.exe'
$problems = @()
$install = & $vswhere -products '*' -all -property installationPath | Where-Object {
    Test-Path "$_/VC/Tools/MSVC/14.44.*/bin/Hostx64/x64/cl.exe"
} | Select-Object -First 1
if (!$install) {
    $problems += 'MSVC v143 14.44 for x64 with ATL and MFC'
} else {
    foreach ($header in 'afx.h','atlbase.h') {
        if (!(Test-Path "$install/VC/Tools/MSVC/14.44.*/atlmfc/include/$header")) {
            $problems += "Missing ATL/MFC header $header"
        }
    }
}
foreach ($tool in 'git','python','cmake','cargo') {
    if (!(Get-Command $tool -ErrorAction SilentlyContinue)) { $problems += $tool }
}
if (!$TestOnly -and ($env:TDESKTOP_API_ID -notmatch '^[1-9]\d*$' -or
    $env:TDESKTOP_API_HASH -notmatch '^[a-fA-F0-9]{32}$')) {
    $problems += 'TDESKTOP_API_ID and TDESKTOP_API_HASH for distribution'
}
if ($problems.Count) { throw ($problems -join ', ') }
if ($CheckOnly) { Write-Output 'Native toolchain found'; return }

Push-Location $root
try {
    Import-Module "$install/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $install -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64 -vcvars_ver=14.44'
    if ($env:VCToolsVersion -notlike '14.44.*') { throw 'Expected MSVC 14.44' }
    git submodule update --init --recursive --jobs $Jobs
    if ($LASTEXITCODE) { throw 'Submodule checkout failed' }
    if (!$SkipPrepare) {
        & './desktop/Telegram/build/prepare/win.bat' silent
        if ($LASTEXITCODE) { throw 'Desktop dependencies failed' }
    }
    $options = @('-DDESKTOP_APP_DISABLE_AUTOUPDATE=ON','-DCMAKE_CONFIGURATION_TYPES=Release')
    if ($TestOnly) {
        $options += '-DTDESKTOP_API_TEST=ON'
    } else {
        $options += @('-DTDESKTOP_API_TEST=OFF',"-DTDESKTOP_API_ID=$env:TDESKTOP_API_ID","-DTDESKTOP_API_HASH=$env:TDESKTOP_API_HASH")
    }
    Push-Location desktop/Telegram
    try {
        & './configure.bat' x64 @options
        if ($LASTEXITCODE) { throw 'Configure failed' }
        cmake --build ../out --target Telegram --config Release --parallel $Jobs
        if ($LASTEXITCODE) { throw 'Build failed' }
    } finally { Pop-Location }
    $core = (Resolve-Path 'desktop/out/Release/GlasemCore.exe').Path
    if ($TestOnly) {
        Write-Output "Test build only. Do not distribute $core"
        return
    }
    & "$PSScriptRoot/package.ps1" -NativeCore $core
} finally { Pop-Location }
