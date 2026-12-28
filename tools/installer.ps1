[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Payload,
    [Parameter(Mandatory)][string]$Destination,
    [string]$Wix = "wix",
    [string]$UI = "WixToolset.UI.wixext"
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
$src=(Resolve-Path $Payload).Path
$version=(Get-Item "$src/Glasem.exe").VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Invalid version'}
$dest=[IO.Directory]::CreateDirectory($Destination).FullName
$scratch=[IO.Directory]::CreateDirectory((Join-Path $dest ('msi-'+[guid]::NewGuid()))).FullName
$rtf=Join-Path $scratch 'License.rtf'
$content=[IO.File]::ReadAllText("$root/LICENSE").Replace('\','\\').Replace('{','\{').Replace('}','\}').Replace("`r",'').Replace("`n",'\par ')
[IO.File]::WriteAllText($rtf,'{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 '+$content+'}',[Text.Encoding]::ASCII)
$file=Join-Path $dest "Glasem-$version-win64.msi"
$options = @()
if (Test-Path "$src/core/modules/x64/d3d/d3dcompiler_47.dll") {
    $options += @('-d','D3D=1')
}
if (Test-Path "$src/core/GlasemCore.exe") {
    $options += @('-d','Unified=1')
    $file=Join-Path $dest "Glasem-$version-native-win64.msi"
}
& $Wix build "$PSScriptRoot/Glasem.wxs" -ext $UI -culture ru-RU -arch x64 @options -d "Version=$version" -d "Payload=$src" -d "License=$rtf" -intermediateFolder $scratch -pdbtype none -o $file
if ($LASTEXITCODE){throw 'Windows Installer build failed'}
Get-FileHash $file
