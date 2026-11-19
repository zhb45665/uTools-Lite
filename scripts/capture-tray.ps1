Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$w = 520; $h = 64
$srcX = $bounds.Right - $w
$srcY = $bounds.Bottom - $h
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($srcX, $srcY, 0, 0, $bmp.Size)
$bmp.Save('F:\演示项目代码\utools\release\tray-capture.png', [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()

# Locate pixels close to the tray icon blue (#105eeb ~ r<80, g 50-140, b>200)
$minX = 9999; $minY = 9999; $maxX = 0; $maxY = 0; $count = 0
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
Write-Output ("blue pixels: " + $count)
if ($count -gt 0) {
  $cw = $maxX - $minX + 1; $ch = $maxY - $minY + 1
  Write-Output ("bbox: x=$minX,$minY size=${cw}x${ch}")
  $crop = New-Object System.Drawing.Bitmap([Math]::Max($cw,1), [Math]::Max($ch,1))
  $g2 = [System.Drawing.Graphics]::FromImage($crop)
  $g2.DrawImageUnscaled($bmp, (New-Object System.Drawing.Point(-$minX, -$minY)))
  $big = New-Object System.Drawing.Bitmap($cw * 8, $ch * 8)
  $g3 = [System.Drawing.Graphics]::FromImage($big)
  $g3.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
  $g3.DrawImage($crop, 0, 0, $cw * 8, $ch * 8)
  $big.Save('F:\演示项目代码\utools\release\tray-icon-crop.png', [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Output "saved release\tray-icon-crop.png (8x nearest-neighbor)"
}
