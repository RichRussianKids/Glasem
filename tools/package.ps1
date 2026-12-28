[CmdletBinding()]
param([string]$Destination="target/dist",[string]$Wix="wix",[string]$UI="WixToolset.UI.wixext")
$ErrorActionPreference='Stop'
if ($env:TELEGRAM_API_ID -cnotmatch '^[1-9][0-9]{0,9}$' -or
    [long]$env:TELEGRAM_API_ID -gt [int]::MaxValue -or
    $env:TELEGRAM_API_HASH -notmatch '^[a-f0-9]{32}$') {
    throw 'Set TELEGRAM_API_ID and TELEGRAM_API_HASH for Glasem before packaging.'
}
Push-Location "$PSScriptRoot/.."
try {
    cargo test --release --locked qr_handshake -- --ignored
    if ($LASTEXITCODE) {throw 'Telegram did not issue a QR token. Packaging stopped.'}
    cargo build --release --locked
    if ($LASTEXITCODE) {throw 'Build failed'}
    $meta=cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    $version=$meta.packages[0].version
    $msiVersion=($version -split '-')[0]
    $dest=[IO.Directory]::CreateDirectory($Destination).FullName
    $stage=[IO.Directory]::CreateDirectory((Join-Path $dest ([guid]::NewGuid()))).FullName
    $src=[IO.Directory]::CreateDirectory("$stage/Glasem").FullName
    Copy-Item "$($meta.target_directory)/release/glasem.exe" "$src/Glasem.exe"
    Copy-Item README.md "$src/README.txt"
    Copy-Item LICENSE "$src/LICENSE.txt"
    $name="Glasem-Rust-$version-win64"
    [IO.Compression.ZipFile]::CreateFromDirectory($src,"$dest/$name.zip",[IO.Compression.CompressionLevel]::Optimal,$true)
    $text=[IO.File]::ReadAllText("$src/LICENSE.txt").Replace('\','\\').Replace('{','\{').Replace('}','\}').Replace("`r",'').Replace("`n",'\par ')
    [IO.File]::WriteAllText("$stage/license.rtf",'{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 '+$text+'}',[Text.Encoding]::ASCII)
    & $Wix build "$PSScriptRoot/GlasemRust.wxs" -ext $UI -culture ru-RU -arch x64 -d "Version=$msiVersion" -d "Payload=$src" -d "License=$stage/license.rtf" -intermediateFolder $stage -pdbtype none -o "$dest/$name.msi"
    if ($LASTEXITCODE){throw 'Installer failed'}
    Get-FileHash "$dest/$name.msi","$dest/$name.zip" | Format-List Path,Hash
} finally {Pop-Location}
