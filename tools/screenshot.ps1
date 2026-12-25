# A screenshot of part of the screen: file, x, y, width, height.
param([string]$Out,[int]$X,[int]$Y,[int]$W,[int]$H)
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap $W,$H; $g=[System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($X,$Y,0,0,$bmp.Size); $bmp.Save($Out)
