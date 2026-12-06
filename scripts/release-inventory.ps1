$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Report = Join-Path $Root 'target/release-audit'
New-Item -ItemType Directory -Force -Path $Report | Out-Null
Set-Location $Root
$Raw = cargo metadata --format-version 1
if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
$Metadata = ($Raw -join "`n") | ConvertFrom-Json
$Metadata.packages | Select-Object name,version,license,license_file,source,repository | Sort-Object name,version | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $Report 'rust-dependencies.json')
Copy-Item Cargo.lock (Join-Path $Report 'Cargo.lock')
Push-Location (Join-Path $Root 'apps/desktop')
try {
 $Lock = Get-Content package-lock.json -Raw | ConvertFrom-Json -AsHashtable
 $Packages = foreach ($Key in $Lock.packages.Keys) {
  if (!$Key) { continue }
  $Pkg=$Lock.packages[$Key]
  [pscustomobject]@{path=$Key;version=$Pkg.version;license=$Pkg.license;dev=$Pkg.dev;integrity=$Pkg.integrity}
 }
 $Packages | Sort-Object path | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $Report 'npm-dependencies.json')
 Copy-Item package-lock.json (Join-Path $Report 'package-lock.json')
 npm audit --omit=dev --audit-level=high --json | Set-Content -Encoding utf8 (Join-Path $Report 'npm-audit.json')
 $NpmStatus=$LASTEXITCODE
} finally { Pop-Location }
cargo audit --json | Set-Content -Encoding utf8 (Join-Path $Report 'cargo-audit.json')
$CargoStatus=$LASTEXITCODE
$UnknownRust=@($Metadata.packages | Where-Object { !$_.license -and !$_.license_file -and $_.source })
$UnknownNpm=@($Packages | Where-Object { !$_.license -and !$_.dev })
[pscustomobject]@{rustUnknown=$UnknownRust.name;npmUnknown=$UnknownNpm.path;npmAuditExit=$NpmStatus;cargoAuditExit=$CargoStatus;manualLicenseReviewRequired=$true} | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $Report 'summary.json')
if ($NpmStatus -ne 0 -or $CargoStatus -ne 0) { throw 'Dependency advisory gate failed; inspect reports' }
if ($UnknownRust.Count -or $UnknownNpm.Count) { throw 'Unknown dependency licenses require review' }
