# Draws the app icon (assets/flypad.ico): a controller on a rounded tile. From 32 pixels up it has every button; below
# that, only the two sticks, because the rest would turn into smudges.
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\fdspace\crates\fd-app\assets\flypad.ico'
$tileTop = '#1590AB'; $tileBottom = '#0A5669'; $padColor = '#FFFFFF'
$sides = 16, 20, 24, 32, 40, 48, 64, 128, 256

function Color($hex) { [Drawing.ColorTranslator]::FromHtml($hex) }

function New-Tile([single]$side) {
  $margin = $side * 0.03; $width = $side - 2 * $margin; $arc = $side * 0.44; $far = $margin + $width - $arc
  $path = New-Object Drawing.Drawing2D.GraphicsPath
  $path.AddArc($margin, $margin, $arc, $arc, 180, 90); $path.AddArc($far, $margin, $arc, $arc, 270, 90)
  $path.AddArc($far, $far, $arc, $arc, 0, 90); $path.AddArc($margin, $far, $arc, $arc, 90, 90)
  $path.CloseFigure(); $path
}

# Drawn in a space where the controller goes from 20,55 to 740,519. Shapes inside the outline become holes.
function New-Pad([bool]$allButtons) {
  $path = New-Object Drawing.Drawing2D.GraphicsPath
  $path.AddBezier(112,92, 60,180, 20,300, 20,405); $path.AddBezier(20,405, 20,480, 58,519, 110,518)
  $path.AddBezier(110,518, 128,512, 172,403, 252,403); $path.AddLine(252,403, 508,403)
  $path.AddBezier(508,403, 588,403, 632,512, 650,518); $path.AddBezier(650,518, 702,519, 740,480, 740,405)
  $path.AddBezier(740,405, 740,300, 700,180, 648,92); $path.AddBezier(648,92, 600,62, 540,56, 500,55)
  $path.AddLine(500,55, 260,55); $path.AddBezier(260,55, 220,56, 160,62, 112,92); $path.CloseFigure()
  if (-not $allButtons) {
    $path.AddEllipse(125, 135, 165, 165); $path.AddEllipse(470, 135, 165, 165)
    return $path
  }
  $path.AddEllipse(134, 126, 128, 128); $path.AddEllipse(434, 262, 104, 104)
  foreach ($at in (572, 138), (572, 242), (520, 190), (624, 190)) { $path.AddEllipse($at[0] - 25, $at[1] - 25, 50, 50) }
  $dpad = (256,262), (292,262), (292,296), (326,296), (326,332), (292,332), (292,366), (256,366), (256,332), (222,332), (222,296), (256,296)
  $path.AddPolygon([Drawing.PointF[]]($dpad | ForEach-Object { New-Object Drawing.PointF $_[0], $_[1] }))
  $path
}

function New-Png([int]$side) {
  $big = $side * 8
  $canvas = New-Object Drawing.Bitmap $big, $big
  $g = [Drawing.Graphics]::FromImage($canvas); $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
  $origin = New-Object Drawing.PointF 0, 0; $bottom = New-Object Drawing.PointF 0, $big
  $g.FillPath((New-Object Drawing.Drawing2D.LinearGradientBrush $origin, $bottom, (Color $tileTop), (Color $tileBottom)), (New-Tile $big))
  $small = $side -lt 32
  $scale = $big * $(if ($small) { 0.84 } else { 0.76 }) / 720
  $g.TranslateTransform($big / 2, $big / 2); $g.ScaleTransform($scale, $scale); $g.TranslateTransform(-380, -287)
  $g.FillPath((New-Object Drawing.SolidBrush (Color $padColor)), (New-Pad (-not $small)))

  $final = New-Object Drawing.Bitmap $side, $side
  $f = [Drawing.Graphics]::FromImage($final); $f.InterpolationMode = 'HighQualityBicubic'; $f.PixelOffsetMode = 'HighQuality'
  $f.DrawImage($canvas, 0, 0, $side, $side)
  $png = New-Object IO.MemoryStream
  $final.Save($png, [Drawing.Imaging.ImageFormat]::Png)
  , $png.ToArray()
}

# .ico: a header, one 16-byte entry per size, then the PNG files.
$images = $sides | ForEach-Object { , (New-Png $_) }
$ico = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $ico
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sides.Count)
$offset = 6 + 16 * $sides.Count
for ($i = 0; $i -lt $sides.Count; $i++) {
  $side = [byte]($sides[$i] % 256)  # 0 means 256
  $w.Write($side); $w.Write($side); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
  $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
  $offset += $images[$i].Length
}
$images | ForEach-Object { $w.Write([byte[]]$_) }
[IO.File]::WriteAllBytes($out, $ico.ToArray())
