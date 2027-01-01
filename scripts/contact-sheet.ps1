# -K: height over width of each screenshot. Joins screenshots into a single two-column image. Usage: scripts/contact-sheet.ps1 -Dir <folder> -Names a,b,c -Out <png>
param([string]$Dir, [string]$Names, [string]$Out, [int]$W = 1000, [double]$K = 0.603)
Add-Type -AssemblyName System.Drawing
$n = $Names.Split(','); $h = [int]($W * $K); $rows = [Math]::Ceiling($n.Count / 2)
$b = New-Object Drawing.Bitmap ($W * 2), ($h * $rows); $g = [Drawing.Graphics]::FromImage($b); $g.InterpolationMode = 'HighQualityBicubic'
for ($i = 0; $i -lt $n.Count; $i++) { $m = [Drawing.Image]::FromFile((Join-Path $Dir "$($n[$i]).png")); $g.DrawImage($m, ($i % 2) * $W, [Math]::Floor($i / 2) * $h, $W - 6, $h - 6); $m.Dispose() }
$g.Dispose(); $b.Save($Out); $b.Dispose()
