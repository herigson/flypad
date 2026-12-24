# Draws the tray icons (assets/tray): the outline of assets/pad-front.svg, gray with DualSense Mode off and in the
# accent color with it on. Both tones work on a light and on a dark taskbar.
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\fdspace\crates\fd-app\assets\tray'
$colors = @{ off = '#9AA0AA'; on = '#22A7C0' }
foreach ($name in $colors.Keys) { foreach ($side in 16, 20, 24, 32) {
  $k = 8; $n = $side * $k
  $big = New-Object Drawing.Bitmap $n, $n
  $g = [Drawing.Graphics]::FromImage($big); $g.SmoothingMode = 'AntiAlias'
  $scale = $n / 740.0
  $g.ScaleTransform($scale, $scale); $g.TranslateTransform(-10, 84)
  $p = New-Object Drawing.Drawing2D.GraphicsPath
  $p.AddBezier(112,92, 60,180, 20,300, 20,405); $p.AddBezier(20,405, 20,480, 58,519, 110,518)
  $p.AddBezier(110,518, 128,512, 172,403, 252,403); $p.AddLine(252,403, 508,403)
  $p.AddBezier(508,403, 588,403, 632,512, 650,518); $p.AddBezier(650,518, 702,519, 740,480, 740,405)
  $p.AddBezier(740,405, 740,300, 700,180, 648,92); $p.AddBezier(648,92, 600,62, 540,56, 500,55)
  $p.AddLine(500,55, 260,55); $p.AddBezier(260,55, 220,56, 160,62, 112,92); $p.CloseFigure()
  # the two sticks, as holes
  $p.AddEllipse(145, 145, 130, 130); $p.AddEllipse(485, 145, 130, 130)
  $brush = New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($colors[$name]))
  $g.FillPath($brush, $p)
  $icon = New-Object Drawing.Bitmap $side, $side
  $f = [Drawing.Graphics]::FromImage($icon); $f.InterpolationMode = 'HighQualityBicubic'; $f.PixelOffsetMode = 'HighQuality'
  $f.DrawImage($big, 0, 0, $side, $side)
  $icon.Save((Join-Path $out "$name-$side.png"), [Drawing.Imaging.ImageFormat]::Png)
} }
