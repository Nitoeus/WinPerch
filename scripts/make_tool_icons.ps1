# Draws the icons of WinPerch's own programs into assets
Add-Type -AssemblyName System.Drawing
$out = Join-Path (Split-Path -Parent $PSScriptRoot) "assets"
$big = 1024

function New-Rounded([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

function New-Solid([string]$hex) { New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($hex)) }

# The same picture in several sizes, for the exe.
function Save-Ico([Drawing.Bitmap]$from, [string]$path) {
    $sides = 16, 24, 32, 48, 256
    $all = foreach ($side in $sides) {
        $b = New-Object Drawing.Bitmap $side, $side
        $g = [Drawing.Graphics]::FromImage($b)
        $g.InterpolationMode = "HighQualityBicubic"; $g.PixelOffsetMode = "HighQuality"
        $g.DrawImage($from, 0, 0, $side, $side)
        $m = New-Object IO.MemoryStream
        $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $b.Dispose()
        , $m.ToArray()
    }
    $w = New-Object IO.BinaryWriter ([IO.File]::Create($path))
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sides.Count)
    $at = 6 + 16 * $sides.Count
    for ($i = 0; $i -lt $sides.Count; $i++) {
        # 256 is written as 0.
        $side = [byte]($sides[$i] % 256)
        $w.Write($side); $w.Write($side); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
        $w.Write([uint32]$all[$i].Length); $w.Write([uint32]$at)
        $at += $all[$i].Length
    }
    $all | ForEach-Object { $w.Write([byte[]]$_) }
    $w.Close()
}

function Save-Icon([string]$name, [string]$top, [string]$bottom, [scriptblock]$draw, [switch]$PngOnly) {
    $b = New-Object Drawing.Bitmap $big, $big
    $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = "AntiAlias"
    $ends = [Drawing.ColorTranslator]::FromHtml($top), [Drawing.ColorTranslator]::FromHtml($bottom)
    $ground = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.Point 0, 0), (New-Object Drawing.Point 0, $big), $ends[0], $ends[1]
    $g.FillPath($ground, (New-Rounded 64 64 896 896 210))
    & $draw $g
    $small = New-Object Drawing.Bitmap 256, 256
    $s = [Drawing.Graphics]::FromImage($small)
    $s.InterpolationMode = "HighQualityBicubic"
    $s.PixelOffsetMode = "HighQuality"
    $s.DrawImage($b, 0, 0, 256, 256)
    $small.Save((Join-Path $out $name), [Drawing.Imaging.ImageFormat]::Png)
    if (-not $PngOnly) { Save-Ico $b ([IO.Path]::ChangeExtension((Join-Path $out $name), "ico")) }
    $g.Dispose(); $s.Dispose(); $b.Dispose(); $small.Dispose()
}

Save-Icon "calculator.png" "#22A6B3" "#0B5F78" {
    param($g)
    $g.FillPath((New-Solid "#E9FBFD"), (New-Rounded 234 214 556 164 52))
    foreach ($row in 0..2) {
        foreach ($col in 0..2) {
            $color = if ($col -eq 2) { "#FFC861" } else { "#FFFFFF" }
            $g.FillPath((New-Solid $color), (New-Rounded (234 + $col * 200) (442 + $row * 136) 156 100 40))
        }
    }
}

Save-Icon "notes.png" "#FFD24D" "#F29A1F" {
    param($g)
    $g.FillPath((New-Solid "#FFFDF5"), (New-Rounded 252 222 520 580 64))
    foreach ($line in @(@(330, 340, "#F29A1F"), @(440, 364, "#D9CDB4"), @(540, 364, "#D9CDB4"), @(640, 230, "#D9CDB4"))) {
        $g.FillPath((New-Solid $line[2]), (New-Rounded 330 $line[0] $line[1] 44 22))
    }
}

Save-Icon "paint.png" "#FF9A6B" "#D6457F" {
    param($g)
    # A stroke of paint, and the brush that left it.
    $pen = New-Object Drawing.Pen ([Drawing.Color]::White), 92
    $pen.StartCap = "Round"; $pen.EndCap = "Round"
    $g.DrawBezier($pen, 250, 700, 400, 560, 470, 860, 640, 740)
    $state = $g.Save()
    $g.TranslateTransform(560, 520); $g.RotateTransform(45)
    $g.FillPath((New-Solid "#3B2150"), (New-Rounded -52 -420 104 330 50))
    $g.FillRectangle((New-Solid "#FFE1A8"), -58, -120, 116, 74)
    $tip = New-Object Drawing.Drawing2D.GraphicsPath
    $tip.AddBezier(-58, -46, -84, 60, -30, 110, 0, 190)
    $tip.AddBezier(0, 190, 30, 110, 84, 60, 58, -46)
    $tip.CloseFigure()
    $g.FillPath((New-Solid "#FFFFFF"), $tip)
    $g.Restore($state)
}

Save-Icon "pictures.png" "#5AC8FA" "#2F6FE4" {
    param($g)
    $frame = New-Rounded 222 262 580 500 70
    $g.FillPath((New-Solid "#FFFFFF"), $frame)
    $inside = New-Rounded 262 302 500 420 40
    $g.FillPath((New-Solid "#D6EEFF"), $inside)
    $g.SetClip($inside)
    $g.FillEllipse((New-Solid "#FFC861"), 590, 350, 104, 104)
    $g.FillPolygon((New-Solid "#7CC576"), [Drawing.Point[]]@((New-Object Drawing.Point 430, 740), (New-Object Drawing.Point 620, 500), (New-Object Drawing.Point 810, 740)))
    $g.FillPolygon((New-Solid "#3E9A5B"), [Drawing.Point[]]@((New-Object Drawing.Point 220, 740), (New-Object Drawing.Point 430, 440), (New-Object Drawing.Point 640, 740)))
    $g.ResetClip()
}

Save-Icon "clock.png" "#6E63F2" "#3A2FA8" {
    param($g)
    $g.FillEllipse((New-Solid "#FFFFFF"), 232, 232, 560, 560)
    foreach ($a in 0, 90, 180, 270) {
        $state = $g.Save()
        $g.TranslateTransform(512, 512); $g.RotateTransform($a)
        $g.FillPath((New-Solid "#B9B4EE"), (New-Rounded -14 -238 28 56 14))
        $g.Restore($state)
    }
    $pen = New-Object Drawing.Pen ([Drawing.ColorTranslator]::FromHtml("#2B2370")), 46
    $pen.StartCap = "Round"; $pen.EndCap = "Round"
    $g.DrawLine($pen, 512, 512, 512, 350)
    $g.DrawLine($pen, 512, 512, 626, 578)
    $g.FillEllipse((New-Solid "#FF7A59"), 476, 476, 72, 72)
}

# Opens no files, so the exe needs no icon for it.
Save-Icon "snip.png" "#3CCB8F" "#0E7F78" -PngOnly {
    param($g)
    # The corners of a selection around what was caught.
    $pen = New-Object Drawing.Pen ([Drawing.Color]::White), 60
    $pen.StartCap = "Round"; $pen.EndCap = "Round"; $pen.LineJoin = "Round"
    foreach ($a in 0, 90, 180, 270) {
        $state = $g.Save()
        $g.TranslateTransform(512, 512); $g.RotateTransform($a)
        $g.DrawLines($pen, [Drawing.Point[]]@((New-Object Drawing.Point -262, -120), (New-Object Drawing.Point -262, -262), (New-Object Drawing.Point -120, -262)))
        $g.Restore($state)
    }
    $g.FillPath((New-Solid "#FFFFFF"), (New-Rounded 372 402 280 220 56))
    $g.FillEllipse((New-Solid "#0E7F78"), 442, 442, 140, 140)
    $g.FillEllipse((New-Solid "#FFC861"), 476, 476, 72, 72)
}
