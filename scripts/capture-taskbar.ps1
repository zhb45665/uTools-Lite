Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$wa = [System.Windows.Forms.Screen]::PrimaryScreen.WorkArea
$topPad = $b.Top - $wa.Top
$botPad = $b.Bottom - $wa.Bottom
$leftPad = $b.Left - $wa.Left
$rightPad = $b.Right - $wa.Right
Write-Output ("screen: " + $b.Width + "x" + $b.Height + "  workarea: " + $wa.Width + "x" + $wa.Height)
Write-Output ("taskbar padding  top=$topPad bottom=$botPad left=$leftPad right=$rightPad")

if ($botPad -le 0 -and $topPad -le 0) {
  Write-Output "taskbar likely auto-hidden (workarea == screen bounds); capturing bottom 48px anyway"
  $botPad = 48
}

$srcX = $b.Left
$srcY = $b.Bottom - $botPad
$w = $b.Width
$h = $botPad + 6
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($srcX, $srcY, 0, 0, $bmp.Size)
$g.Dispose()
$bmp.Save('F:\演示项目代码\utools\release\taskbar-capture.png', [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output ("taskbar strip saved: " + $w + "x" + $h)

# Within the strip, find the tray icon blue (r<80, g 50-140, b>200)
$minX = 999999; $minY = 999999; $maxX = 0; $maxY = 0; $count = 0
for ($y = 0; $y -lt $h; $y++) {
  for ($x = 0; $x -lt $w; $x++) {
    $c = $bmp.GetPixel($x, $y)
    if ($c.B -gt 200 -and $c.R -lt 80 -and $c.G -gt 50 -and $c.G -lt 140) {
      $count++
      if ($x -lt $minX) { $minX = $x }
      if ($x -gt $maxX) { $maxX = $x }
      if ($y -lt $minY) { $minY = $y }
      if ($y -gt $maxY) { $maxY = $y }
    }
  }
}
Write-Output ("icon-blue pixels in taskbar strip: " + $count)
if ($count -gt 0) {
  $cw = $maxX - $minX + 1; $ch = $maxY - $minY + 1
  Write-Output ("icon bbox in strip: x=$minX,y=$minY size=${cw}x${ch}")
  $pad = 3
  $cx0 = [Math]::Max(0, $minX - $pad)
  $cy0 = [Math]::Max(0, $minY - $pad)
  $cw2 = [Math]::Min($w - $cx0, $cw + 2 * $pad)
  $ch2 = [Math]::Min($h - $cy0, $ch + 2 * $pad)
  $crop = New-Object System.Drawing.Bitmap($cw2, $ch2)
  $g2 = [System.Drawing.Graphics]::FromImage($crop)
  $g2.DrawImageUnscaled($bmp, (New-Object System.Drawing.Point(-$cx0, -$cy0)))
  $sw = [int]$cw2 * 12
  $sh = [int]$ch2 * 12
  $big = New-Object System.Drawing.Bitmap($sw, $sh)
  $g3 = [System.Drawing.Graphics]::FromImage($big)
  $g3.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
  $g3.DrawImage($crop, 0, 0, $sw, $sh)
  $big.Save('F:\演示项目代码\utools\release\tray-icon-crop.png', [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Output "saved release\tray-icon-crop.png (12x nearest-neighbor)"
}
$bmp.Dispose()
