# Stacks the lower part of several screenshots into one image, each under its name.
param([string[]]$In, [string]$Out, [int]$Keep = 330)
Add-Type -AssemblyName System.Drawing
$imgs = $In | ForEach-Object { [System.Drawing.Image]::FromFile($_) }
$w = ($imgs | Measure-Object Width -Maximum).Maximum
$h = 0; foreach ($i in $imgs) { $h += [math]::Min($Keep, $i.Height) + 18 }
$bmp = New-Object System.Drawing.Bitmap ([int]$w), ([int]$h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::White)
$font = New-Object System.Drawing.Font 'Consolas', 10
$y = 0
for ($n = 0; $n -lt $imgs.Count; $n++) {
    $i = $imgs[$n]; $k = [math]::Min($Keep, $i.Height)
    $g.DrawString((Split-Path $In[$n] -Leaf), $font, [System.Drawing.Brushes]::Black, 2, $y)
    $y += 18
    $src = New-Object System.Drawing.Rectangle 0, ($i.Height - $k), $i.Width, $k
    $g.DrawImage($i, (New-Object System.Drawing.Rectangle 0, $y, $i.Width, $k), $src, [System.Drawing.GraphicsUnit]::Pixel)
    $y += $k
}
$bmp.Save($Out); $g.Dispose(); $bmp.Dispose(); $imgs | ForEach-Object { $_.Dispose() }
