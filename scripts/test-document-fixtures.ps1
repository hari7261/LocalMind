param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference='Stop'
$Executable=(Resolve-Path $Executable).Path
Add-Type -AssemblyName System.Drawing
$Dir=Join-Path $env:TEMP ('localmind-fixtures-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $Dir | Out-Null
function Parse-Document([string]$Mode,[byte[]]$Bytes) {
 $Info=New-Object System.Diagnostics.ProcessStartInfo
 $Info.FileName=$Executable
 $Info.Arguments="--parse-document $Mode"
 $Info.UseShellExecute=$false
 $Info.CreateNoWindow=$true
 $Info.RedirectStandardInput=$true
 $Info.RedirectStandardOutput=$true
 $Info.RedirectStandardError=$true
 # Windows PowerShell's Process can emit the console input encoding preamble
 # when it creates StandardInput. Keep the fixture's binary prefix intact.
 $oldEncoding=[Console]::InputEncoding
 try {
  [Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
  $p=[Diagnostics.Process]::Start($Info)
 } finally { [Console]::InputEncoding=$oldEncoding }
 try {
  $read=$p.StandardOutput.ReadToEndAsync()
  $err=$p.StandardError.ReadToEndAsync()
  $inputPipe=$p.StandardInput.BaseStream
  $inputPipe.Write($Bytes,0,$Bytes.Length)
  $inputPipe.Dispose()
  if (!$p.WaitForExit(130000)) { $p.Kill();throw "Parser timed out: $Mode" }
  if ($p.ExitCode -ne 0) { throw "Parser failed: $Mode $($err.Result)" }
  $raw=$read.Result
  $result=$raw | ConvertFrom-Json
  if ($result.PSObject.Properties.Name -notcontains 'Ok') { throw "Parser returned error for $Mode : $raw" }
  return [string]$result.Ok
 } finally { $p.Dispose() }
}
function Assert-Text([string]$Text,[string]$Mode) {
 if ($Text -notmatch 'INVOICE' -or $Text -notmatch '42') { throw "Expected invoice fixture text missing for $Mode : $Text" }
 Write-Output "PASS: $Mode fixture"
}
function Make-Pdf([byte[]]$Jpeg,[int]$Width,[int]$Height) {
 $mem=New-Object IO.MemoryStream
 $enc=[Text.Encoding]::ASCII
 function Write-Ascii([string]$s) { $b=$enc.GetBytes($s);$mem.Write($b,0,$b.Length) }
 $offsets=New-Object 'System.Collections.Generic.List[long]'
 Write-Ascii "%PDF-1.4`n"
 $offsets.Add($mem.Position);Write-Ascii "1 0 obj`n<< /Type /Catalog /Pages 2 0 R >>`nendobj`n"
 $offsets.Add($mem.Position);Write-Ascii "2 0 obj`n<< /Type /Pages /Kids [3 0 R] /Count 1 >>`nendobj`n"
 $offsets.Add($mem.Position)
 if ($Jpeg.Length -gt 0) { Write-Ascii "3 0 obj`n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 900 300] /Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>`nendobj`n";$stream="q 900 0 0 300 0 0 cm /Im0 Do Q" }
 else { Write-Ascii "3 0 obj`n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 900 300] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>`nendobj`n";$stream="BT /F1 72 Tf 50 130 Td (INVOICE 42) Tj ET" }
 $offsets.Add($mem.Position);Write-Ascii "4 0 obj`n<< /Length $($enc.GetByteCount($stream)) >>`nstream`n$stream`nendstream`nendobj`n"
 $offsets.Add($mem.Position)
 if ($Jpeg.Length -gt 0) { Write-Ascii "5 0 obj`n<< /Type /XObject /Subtype /Image /Width $Width /Height $Height /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length $($Jpeg.Length) >>`nstream`n";$mem.Write($Jpeg,0,$Jpeg.Length);Write-Ascii "`nendstream`nendobj`n" }
 else { Write-Ascii "5 0 obj`n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>`nendobj`n" }
 $xref=$mem.Position
 Write-Ascii "xref`n0 6`n0000000000 65535 f `n"
 foreach($o in $offsets){Write-Ascii ("{0:D10} 00000 n `n" -f $o)}
 Write-Ascii "trailer`n<< /Size 6 /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n"
 $bytes=$mem.ToArray();$mem.Dispose();return ,$bytes
}
try {
 Assert-Text (Parse-Document 'txt' ([Text.Encoding]::UTF8.GetBytes('INVOICE 42'))) 'UTF-8'
 Assert-Text (Parse-Document 'pdf' (Make-Pdf ([byte[]]@()) 0 0)) 'text PDF'
 $bmp=New-Object Drawing.Bitmap(1800,600,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
 $gfx=[Drawing.Graphics]::FromImage($bmp)
 $font=New-Object Drawing.Font('Arial',150,[Drawing.FontStyle]::Bold,[Drawing.GraphicsUnit]::Pixel)
 try {
  $gfx.Clear([Drawing.Color]::White)
  $gfx.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $gfx.DrawString('INVOICE 42',$font,[Drawing.Brushes]::Black,80,160)
  $png=Join-Path $Dir 'fixture.png';$jpg=Join-Path $Dir 'fixture.jpg'
  $bmp.Save($png,[Drawing.Imaging.ImageFormat]::Png)
  $bmp.Save($jpg,[Drawing.Imaging.ImageFormat]::Jpeg)
 } finally { $font.Dispose();$gfx.Dispose();$bmp.Dispose() }
 Assert-Text (Parse-Document 'png' ([IO.File]::ReadAllBytes($png))) 'image OCR'
 Assert-Text (Parse-Document 'ocr-pdf' (Make-Pdf ([IO.File]::ReadAllBytes($jpg)) 1800 600)) 'scanned PDF OCR'
} finally { Remove-Item $Dir -Recurse -Force }
