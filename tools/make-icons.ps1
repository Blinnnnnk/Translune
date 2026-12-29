Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'
$outDir = 'D:\AI projects\AI translator\src-tauri\icons'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

function New-Icon([int]$size, [string]$out) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([System.Drawing.Color]::Transparent)

    $r = [Math]::Round($size * 0.23)
    $d = $r * 2
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($size - $d, 0, $d, $d, 270, 90)
    $path.AddArc($size - $d, $size - $d, $d, $d, 0, 90)
    $path.AddArc(0, $size - $d, $d, $d, 90, 90)
    $path.CloseFigure()

    $p1 = New-Object System.Drawing.Point(0, 0)
    $p2 = New-Object System.Drawing.Point($size, $size)
    $c1 = [System.Drawing.Color]::FromArgb(255, 72, 108, 255)
    $c2 = [System.Drawing.Color]::FromArgb(255, 52, 208, 196)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($p1, $p2, $c1, $c2)
    $g.FillPath($brush, $path)

    # top highlight
    $p3 = New-Object System.Drawing.Point(0, [int]($size * 0.55))
    $hl = New-Object System.Drawing.Drawing2D.LinearGradientBrush($p1, $p3, [System.Drawing.Color]::FromArgb(70, 255, 255, 255), [System.Drawing.Color]::FromArgb(0, 255, 255, 255))
    $g.FillPath($hl, $path)

    $glyph = [string][char]0x8BD1
    $fontSize = [single]($size * 0.56)
    $font = New-Object System.Drawing.Font('Microsoft YaHei', $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $fmt = New-Object System.Drawing.StringFormat
    $fmt.Alignment = [System.Drawing.StringAlignment]::Center
    $fmt.LineAlignment = [System.Drawing.StringAlignment]::Center
    $rect = New-Object System.Drawing.RectangleF(0, [single](-$size * 0.03), $size, $size)
    $g.DrawString($glyph, $font, [System.Drawing.Brushes]::White, $rect, $fmt)

    $bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose(); $font.Dispose(); $brush.Dispose(); $hl.Dispose(); $path.Dispose()
}

foreach ($s in 16, 24, 32, 48, 64, 128, 256) {
    New-Icon $s (Join-Path $outDir "$s.png")
}
Copy-Item (Join-Path $outDir '32.png') (Join-Path $outDir '32x32.png') -Force
Copy-Item (Join-Path $outDir '128.png') (Join-Path $outDir '128x128.png') -Force
Copy-Item (Join-Path $outDir '256.png') (Join-Path $outDir 'icon.png') -Force
Write-Output 'icons rendered'
