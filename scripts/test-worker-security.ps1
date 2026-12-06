$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $Root
cargo build -p localmind-desktop
if ($LASTEXITCODE -ne 0) { throw 'Worker probe build failed' }
$Probe = Join-Path $env:TEMP ('localmind-probe-' + [Guid]::NewGuid() + '.txt')
try {
 [IO.File]::WriteAllText($Probe,'unchanged')
 $Exe = Join-Path $Root 'target/debug/localmind-desktop.exe'
 $Output = & $Exe --worker-security-probe $Probe
 if ($LASTEXITCODE -ne 0 -or ($Output -join '') -notmatch 'write-denied') { throw "Low-integrity probe failed: $Output" }
 if ([IO.File]::ReadAllText($Probe) -ne 'unchanged') { throw 'Worker changed the protected probe file' }
} finally {
 Remove-Item $Probe -ErrorAction SilentlyContinue
}
