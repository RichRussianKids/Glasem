# Derive a complete palette from the exact version used by the Qt client.
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '../desktop/Telegram/Resources'
$zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $root 'night.tdesktop-theme'))
try {
    $reader = [IO.StreamReader]::new($zip.GetEntry('colors.tdesktop-theme').Open())
    $source = $reader.ReadToEnd()
    $reader.Dispose()
} finally { $zip.Dispose() }

$colors = @{
    windowBg='171b22'; windowFg='f5f7fb'; windowBgOver='242b35'; windowBgRipple='303c47'
    windowSubTextFg='9daabc'; windowSubTextFgOver='c1cada'; windowBoldFg='f9fbff'
    windowBgActive='3283a4'; windowActiveTextFg='82d8ee'; activeButtonBg='247a99'
    activeButtonBgOver='2986a8'; activeButtonBgRipple='329abc'; activeLineFg='80d1e8'
    lightButtonBg='171b22'; lightButtonFg='85d3e7'; lightButtonBgOver='222a34'
    titleBg='14181f'; titleBgActive='14181f'; titleButtonFg='8593a6'
    titleButtonBgActive='14181f'; titleButtonCloseBgActive='14181f'
    titleButtonFgActive='c6d1de'; titleButtonBgOver='262e39'; titleButtonBgActiveOver='2b3441'
    dialogsBg='14181f'; dialogsBgActive='28465a'; dialogsBgOver='222932'
    dialogsNameFg='eef3f8'; dialogsTextFg='a3afbf'; dialogsTextFgActive='daedf6'
    dialogsTextFgService='8ad7e9'; dialogsTextFgServiceOver='a3d8e6'
    dialogsUnreadBg='237e9b'; dialogsUnreadBgMuted='425064'; dialogsDateFg='92a2b8'
    dialogsDateFgActive='b5d6e4'; dialogsDateFgOver='b9c9de'
    msgInBg='242b36'; msgOutBg='20485c'; msgInDateFg='a5b4c6'; msgOutDateFg='94cfdf'
    msgInBgSelected='33546a'; msgOutBgSelected='286780'
    historyTextOutFg='effaff'; historyTextInFg='f7f8fb'
    historyComposeAreaBg='171c24'; historyComposeIconFg='a0acbd'
    historySendIconFg='7ccee7'; historySendIconFgOver='ade9f8'
}
$matched = @{}
$palette = [regex]::Replace($source,'(?m)^([a-zA-Z0-9_]+):\s*([^;]+);',{
    param($match)
    $key = $match.Groups[1].Value
    if ($colors.ContainsKey($key)) {
        $matched[$key] = $true
        return $key + ': #' + $colors[$key] + ';'
    }
    return $match.Value
})
if ($matched.Count -ne $colors.Count) {throw ("Missing keys " + (($colors.Keys | Where-Object {!$matched.ContainsKey($_)}) -join ', '))}

# A soft, low-contrast three-colour gradient under the conversation.
Add-Type -AssemblyName System.Drawing
$image = [Drawing.Bitmap]::new(1200,900)
$g = [Drawing.Graphics]::FromImage($image)
$brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(0,0,1200,900),
    [Drawing.Color]::FromArgb(24,43,53),[Drawing.Color]::FromArgb(36,31,50),38.0)
$stops = [Drawing.Drawing2D.ColorBlend]::new(4)
$stops.Colors = [Drawing.Color[]]@([Drawing.Color]::FromArgb(23,48,57),[Drawing.Color]::FromArgb(16,25,34),
    [Drawing.Color]::FromArgb(18,21,30),[Drawing.Color]::FromArgb(43,37,56))
$stops.Positions = [single[]]@(0,0.36,0.68,1)
$brush.InterpolationColors = $stops
$g.FillRectangle($brush,0,0,1200,900)
$brush.Dispose()
$g.Dispose()
$stream = [IO.MemoryStream]::new()
$image.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
$image.Dispose()
$file = [IO.File]::Create((Join-Path $root 'Glasem.tdesktop-theme'))
$theme = [IO.Compression.ZipArchive]::new($file,[IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($name in 'colors.tdesktop-theme','background.png') {
        $entry=$theme.CreateEntry($name)
        $entry.LastWriteTime=[DateTimeOffset]::new(2026,1,1,0,0,0,[TimeSpan]::Zero)
        $out=$entry.Open()
        if ($name -eq 'background.png') { $out.Write($stream.ToArray()) }
        else { $out.Write([Text.Encoding]::UTF8.GetBytes($palette)) }
        $out.Dispose()
    }
} finally { $theme.Dispose(); $stream.Dispose(); $file.Dispose() }
Write-Output "Glasem theme ready, $($matched.Count) custom colours."
