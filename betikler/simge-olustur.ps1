# SAP Kokpit uygulama simgesini (icon.png + çok boyutlu icon.ico) üretir.
# Simge: komut oku (Claude) ve bağlı sistemler (Dev, Test, kırmızı Canlı). Aynı çizim ui/index.html içinde de var.
Add-Type -AssemblyName System.Drawing
$dir = Join-Path (Split-Path $PSScriptRoot -Parent) 'crates\kokpit\icons'

function New-Icon([int]$size) {
    $bmp = New-Object Drawing.Bitmap $size, $size
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.Clear([Drawing.Color]::Transparent)
    $s = $size / 256.0

    # Arka plan: yuvarlak kare, çapraz degrade
    $r = 56 * $s; $m = 8 * $s; $w = $size - 2 * $m
    $path = New-Object Drawing.Drawing2D.GraphicsPath
    $path.AddArc($m, $m, $r, $r, 180, 90)
    $path.AddArc($m + $w - $r, $m, $r, $r, 270, 90)
    $path.AddArc($m + $w - $r, $m + $w - $r, $r, $r, 0, 90)
    $path.AddArc($m, $m + $w - $r, $r, $r, 90, 90)
    $path.CloseFigure()
    $bg = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF 0, 0), (New-Object Drawing.PointF $size, $size), ([Drawing.Color]::FromArgb(255, 30, 58, 138)), ([Drawing.Color]::FromArgb(255, 14, 116, 144))
    $g.FillPath($bg, $path)

    # Çizgiler 256'lık karede: komut oku + üç sistem
    $line = {
        param($color, $width, [single[]]$xy)
        $pen = New-Object Drawing.Pen ([Drawing.ColorTranslator]::FromHtml($color)), ($width * $s)
        $pen.StartCap = 'Round'; $pen.EndCap = 'Round'; $pen.LineJoin = 'Round'
        $pts = for ($i = 0; $i -lt $xy.Count; $i += 2) { New-Object Drawing.PointF ($xy[$i] * $s), ($xy[$i + 1] * $s) }
        $g.DrawLines($pen, [Drawing.PointF[]]$pts)
        $pen.Dispose()
    }
    & $line '#ffffff' 25 @(58, 86, 100, 128, 58, 170)
    & $line '#ffffff' 27 @(146, 80, 198, 80)
    & $line '#7dd3fc' 27 @(146, 128, 198, 128)
    & $line '#ff6b57' 27 @(146, 176, 198, 176)
    $g.Dispose()
    $bmp
}

# icon.png (256)
$png = New-Icon 256
$png.Save((Join-Path $dir 'icon.png'), [Drawing.Imaging.ImageFormat]::Png)
$png.Dispose()

# icon.ico: PNG sıkıştırmalı çok boyutlu ICO
$sizes = 16, 24, 32, 48, 64, 128, 256
$images = foreach ($sz in $sizes) {
    $b = New-Icon $sz; $ms = New-Object IO.MemoryStream
    $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
    , $ms.ToArray()
}
$out = New-Object IO.MemoryStream
$bw = New-Object IO.BinaryWriter $out
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $sz = $sizes[$i]; $data = $images[$i]
    $bw.Write([byte]($(if ($sz -ge 256) { 0 } else { $sz })))
    $bw.Write([byte]($(if ($sz -ge 256) { 0 } else { $sz })))
    $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([uint16]1); $bw.Write([uint16]32)
    $bw.Write([uint32]$data.Length); $bw.Write([uint32]$offset)
    $offset += $data.Length
}
foreach ($d in $images) { $bw.Write($d) }
$bw.Flush()
[IO.File]::WriteAllBytes((Join-Path $dir 'icon.ico'), $out.ToArray())
Write-Host 'icon.png ve icon.ico oluşturuldu.'
