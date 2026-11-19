Add-Type -AssemblyName System.Drawing

$bmp = [System.Drawing.Bitmap]::FromFile('F:\演示项目代码\utools\release\screen-capture.png')
$w = $bmp.Width; $h = $bmp.Height
Write-Output ("image: ${w}x${h}")

# For rows from bottom up, compute mean color + stddev over x samples.
# Taskbar rows are nearly uniform; wallpaper rows vary.
function RowStats([System.Drawing.Bitmap]$bmp, [int]$y) {
  $n = 0; $sr = 0.0; $sg = 0.0; $sb = 0.0
  $srr = 0.0; $sgg = 0.0; $sbb = 0.0
  for ($x = 0; $x -lt $w; $x += 16) {
    $c = $bmp.GetPixel($x, $y)
    $r = [double]$c.R; $g2 = [double]$c.G; $b = [double]$c.B
    $sr += $r; $sg += $g2; $sb += $b
    $srr += $r * $r; $sgg += $g2 * $g2; $sbb += $b * $b
    $n++
  }
  $mr = $sr / $n; $mg = $sg / $n; $mb = $sb / $n
  $vr = $srr / $n - $mr * $mr; $vg = $sgg / $n - $mg * $mg; $vb = $sbb / $n - $mb * $mb
  $sd = [Math]::Sqrt([Math]::Max(0.0, ($vr + $vg + $vb) / 3))
  return @{ Mean = "$([int]$mr),$([int]$mg),$([int]$mb)"; SD = [Math]::Round($sd, 1) }
}

$taskbarTop = -1
$run = 0
for ($y = $h - 1; $y -ge ($h - 240); $y--) {
  $s = RowStats $bmp $y
  if ($s.SD -lt 18) { $run++ } else { $run = 0 }
  if ($run -ge 36) { $taskbarTop = $y + 35; break }
}
if ($taskbarTop -lt 0) {
  Write-Output "no uniform bottom strip found (taskbar may be auto-hidden or on another edge)"
  # dump last 8 row stats for diagnosis
  for ($y = $h - 8; $y -lt $h; $y++) {
    $s = RowStats $bmp $y
    Write-Output ("y=$y mean=$($s.Mean) sd=$($s.SD)")
  }
  $bmp.Dispose()
  return
}
$tbH = $h - $taskbarTop
Write-Output ("taskbar: top y=$taskbarTop height=${tbH}")

# Crop full taskbar strip
$strip = New-Object System.Drawing.Bitmap($w, $tbH)
$gs = [System.Drawing.Graphics]::FromImage($strip)
$gs.DrawImageUnscaled($bmp, (New-Object System.Drawing.Point(0, -$taskbarTop)))
$strip.Save('F:\演示项目代码\utools\release\taskbar-capture.png', [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output "saved release\taskbar-capture.png (full strip, unscaled)"

# Crop right 560px (tray + clock zone), 3x zoom
$rw = 560
$rc = New-Object System.Drawing.Bitmap($rw, $tbH)
$gr = [System.Drawing.Graphics]::FromImage($rc)
$gr.DrawImageUnscaled($strip, (New-Object System.Drawing.Point(-($w - $rw), 0)))
$zoomW = $rw * 3; $zoomH = $tbH * 3
$zoom = New-Object System.Drawing.Bitmap($zoomW, $zoomH)
$gz = [System.Drawing.Graphics]::FromImage($zoom)
$gz.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$gz.DrawImage($rc, 0, 0, $zoomW, $zoomH)
$zoom.Save('F:\演示项目代码\utools\release\taskbar-tray-3x.png', [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output "saved release\taskbar-tray-3x.png (right 560px, 3x)"

# Count icon-blue pixels inside the strip (tray icon blue #105eeb)
$count = 0; $minX = 999999; $maxX = 0; $minY = 999999; $maxY = 0
for ($y = 0; $y -lt $tbH; $y++) {
  for ($x = 0; $x -lt $w; $x++) {
    $c = $strip.GetPixel($x, $y)
    if ($c.B -gt 200 -and $c.R -lt 80 -and $c.G -gt 50 -and $c.G -lt 140) {
      $count++
      if ($x -lt $minX) { $minX = $x }
      if ($x -gt $maxX) { $maxX = $x }
      if ($y -lt $minY) { $minY = $y }
      if ($y -gt $maxY) { $maxY = $y }
    }
  }
}
Write-Output ("icon-blue pixels in strip: " + $count)
if ($count -gt 0) {
  Write-Output ("icon bbox in strip: x=$minX..$maxX y=$minY..$maxY")
}
$strip.Dispose(); $rc.Dispose(); $zoom.Dispose(); $bmp.Dispose()
