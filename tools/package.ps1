[CmdletBinding()]
param(
    [string] $Archive,
    [string] $NativeCore,
    [string] $Destination = (Join-Path $PSScriptRoot '../target/dist')
)
$ErrorActionPreference = 'Stop'
if ($Archive -and $NativeCore) { throw 'Choose the official archive or your native Qt build.' }
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dest = [IO.Path]::GetFullPath($Destination)
[IO.Directory]::CreateDirectory($dest) | Out-Null
$stage = Join-Path $dest ('build-' + [guid]::NewGuid().ToString('N'))
$payload = Join-Path $stage 'Glasem'
$core = Join-Path $payload 'core'
[IO.Directory]::CreateDirectory($core) | Out-Null
$oldDigest = $env:GLASEM_NATIVE_SHA256
Push-Location $root
try {
    if ($NativeCore) {
        $bin = (Resolve-Path $NativeCore).Path
        if ([IO.Path]::GetFileName($bin) -ne 'GlasemCore.exe') { throw 'Expected a GlasemCore.exe build.' }
        $env:GLASEM_NATIVE_SHA256 = (Get-FileHash $bin).Hash.ToLowerInvariant()
        Copy-Item -LiteralPath $bin -Destination $core
        $support = Join-Path (Split-Path $bin) 'modules'
        if (Test-Path $support) { Copy-Item -LiteralPath $support -Destination $core -Recurse }
        $name = 'Glasem-native-win64.zip'
    } else {
        $env:GLASEM_NATIVE_SHA256 = $null
        if (!$Archive) {
            $Archive = Join-Path $stage 'AyuGram.zip'
            Invoke-WebRequest 'https://github.com/AyuGram/AyuGramDesktop/releases/download/v7.2.9/AyuGram.zip' -OutFile $Archive
        }
        $expected = '69aab831164169a6713314bb06792314d4e3af8fba6f1cfbdf2cdcbf44364684'
        if ((Get-FileHash $Archive).Hash -ne $expected) { throw 'Unexpected upstream archive digest.' }
        Expand-Archive -LiteralPath $Archive -DestinationPath $core
        $name = 'Glasem-0.5.1-win64.zip'
    }
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Glasem host build failed.' }
    $target = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    Copy-Item -LiteralPath (Join-Path $target 'release/glasem.exe') -Destination (Join-Path $payload 'Glasem.exe')
    if (!$NativeCore) {
        Copy-Item -LiteralPath (Join-Path $payload 'Glasem.exe') -Destination (Join-Path $payload 'Glasem-Ayu.exe')
    }
    Copy-Item -LiteralPath 'desktop/Telegram/Resources/Glasem.tdesktop-theme' -Destination $payload
    Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $payload 'LICENSE.txt')
    Copy-Item -LiteralPath 'README.md' -Destination (Join-Path $payload 'README.txt')
    $final = Join-Path $dest $name
    if (Test-Path -LiteralPath $final) {throw "Archive already exists at $final"}
    [IO.Compression.ZipFile]::CreateFromDirectory($payload,$final,[IO.Compression.CompressionLevel]::Optimal,$true)
    Get-FileHash -LiteralPath $final
} finally {
    $env:GLASEM_NATIVE_SHA256=$oldDigest
    Pop-Location
}
