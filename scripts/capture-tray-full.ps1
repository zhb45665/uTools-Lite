Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

# Where is the taskbar? work area vs screen bounds on ALL monitors
Write-Output "--- monitors ---"
foreach ($m in [System.Windows.Forms.Screen]::AllScreens) {
  $wa = $m.WorkArea
  Write-Output ("primary=" + $m.Primary + " bounds=" + $m.Bounds + " workarea=" + $wa +
    " => taskbar on: " +
    (if ($wa.Top -gt $m.Bounds.Top) { "top" } else { "" }) +
    (if ($wa.Bottom -lt $m.Bounds.Bottom) { " bottom" } else { "" }) +
    (if ($wa.Left -gt $m.Bounds.Left) { " left" } else { "" }) +
    (if ($wa.Right -lt $m.Bounds.Right) { " right" } else { "" }))
}

# Full-screen capture of primary
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, $bmp.Size)
$g.Dispose()
$bmp.Save('F:\演示项目代码\utools\release\screen-capture.png', [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output ("captured " + $bounds.Width + "x" + $bounds.Height)

# Scan whole screen for the tray icon blue
$minX = 999999; $minY = 999999; $maxX = 0; $maxY = 0; $count = 0
for ($y = 0; $y -lt $bounds.Height; $y += 1) {
  for ($x = 0; $x -lt $bounds.Width; $x += 1) {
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
Write-Output ("blue pixels: " + $count)
if ($count -gt 0) {
  $cw = $maxX - $minX + 1; $ch = $maxY - $minY + 1
  Write-Output ("bbox: x=$minX,y=$minY size=${cw}x${ch}")
  $pad = 4
  $cx0 = [Math]::Max(0, $minX - $pad); $cy0 = [Math]::Max(0, $minY - $pad)
  $cw2 = [Math]::Min($bounds.Width - $cx0, $cw + 2 * $pad)
  $ch2 = [Math]::Min($bounds.Height - $cy0, $ch + 2 * $pad)
  $crop = New-Object System.Drawing.Bitmap($cw2, $ch2)
  $g2 = [System.Drawing.Graphics]::FromImage($crop)
  $g2.DrawImageUnscaled($bmp, (New-Object System.Drawing.Point(-$cx0, -$cy0)))
  $big = New-Object System.Drawing.Bitmap($cw2 * 10, $ch2 * 10)
  $g3 = [System.Drawing.Graphics]::FromImage($big)
  $g3.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
  $g3.DrawImage($crop, 0, 0, $cw2 * 10, $ch2 * 10)
  $big.Save('F:\演示项目代码\utools\release\tray-icon-crop.png', [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Output "saved release\tray-icon-crop.png (10x)"
}
$bmp.Dispose()
