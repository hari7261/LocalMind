param([string]$CertificateThumbprint = '', [string]$TimestampUrl = 'http://timestamp.digicert.com')
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Native = Join-Path $Root 'apps/desktop/src-tauri/native'
$Fixture = Join-Path $Root 'target/test-models'
New-Item -ItemType Directory -Force -Path $Fixture | Out-Null
$Model = Join-Path $Fixture 'Qwen3-0.6B-Q8_0.gguf'
$Expected = '9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031'
if (!(Test-Path $Model)) {
 curl.exe --fail --location --retry 2 --max-time 600 --output $Model https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf
 if ($LASTEXITCODE -ne 0) { throw 'Model download failed' }
}
if ((Get-FileHash $Model -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Expected) { throw 'Model digest mismatch' }
& (Join-Path $PSScriptRoot 'build-engine.ps1')
Copy-Item $Model (Join-Path $Native 'Qwen3-0.6B-Q8_0.gguf') -Force
curl.exe --fail --location --retry 2 --output (Join-Path $Native 'Qwen3-LICENSE.txt') https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/LICENSE
if ($LASTEXITCODE -ne 0) { throw 'Model license download failed; do not redistribute' }
if (!(Select-String -Path (Join-Path $Native 'Qwen3-LICENSE.txt') -Pattern 'Apache License' -Quiet)) { throw 'Unexpected model license' }
@"
Qwen3-0.6B-GGUF, Qwen team
Source: https://huggingface.co/Qwen/Qwen3-0.6B-GGUF
File: Qwen3-0.6B-Q8_0.gguf
SHA256: $Expected
Distributed without modification; see Qwen3-LICENSE.txt.
"@ | Set-Content -Encoding utf8 (Join-Path $Native 'Qwen3-NOTICE.txt')
$Embedding = Join-Path $Fixture 'bge-small-en-v1.5-q8_0.gguf'
$EmbeddingHash = 'f046db1dc724cf4f6f0a0c5917e922823b73eb1d27b8f9a9c2797f7866974804'
if (!(Test-Path $Embedding)) {
 curl.exe --fail --location --retry 2 --max-time 300 --output $Embedding https://huggingface.co/ggml-org/bge-small-en-v1.5-Q8_0-GGUF/resolve/main/bge-small-en-v1.5-q8_0.gguf
 if ($LASTEXITCODE -ne 0) { throw 'Embedding model download failed' }
}
if ((Get-FileHash $Embedding -Algorithm SHA256).Hash.ToLowerInvariant() -ne $EmbeddingHash) { throw 'Embedding model digest mismatch' }
Copy-Item $Embedding (Join-Path $Native 'bge-small-en-v1.5-q8_0.gguf') -Force
Copy-Item (Join-Path $Root 'licenses/BGE-MIT.txt') (Join-Path $Native 'BGE-LICENSE.txt') -Force
@"
BGE-small-en-v1.5 by Beijing Academy of Artificial Intelligence; converted to GGUF by ggml-org.
Source: https://huggingface.co/BAAI/bge-small-en-v1.5
Conversion: https://huggingface.co/ggml-org/bge-small-en-v1.5-Q8_0-GGUF
SHA256: $EmbeddingHash
Model cards declare MIT license; see BGE-LICENSE.txt. Redistribution review required before commercial release.
"@ | Set-Content -Encoding utf8 (Join-Path $Native 'BGE-NOTICE.txt')
function Sign-File([string]$Path) {
 if (!$CertificateThumbprint) { return }
 if ($CertificateThumbprint -notmatch '^[0-9a-fA-F]{40}$') { throw 'Invalid certificate thumbprint' }
 signtool.exe sign /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $Path
 if ($LASTEXITCODE -ne 0) { throw "Signing failed: $Path" }
 signtool.exe verify /pa /all $Path
 if ($LASTEXITCODE -ne 0) { throw "Signature verification failed: $Path" }
}
if ($CertificateThumbprint) {
 if (!(Get-Command signtool.exe -ErrorAction SilentlyContinue)) { throw 'Windows SDK SignTool must be on PATH' }
 Get-ChildItem $Native -Filter '*.exe' | ForEach-Object { Sign-File $_.FullName }
}
# Tauri signs its generated application and installer during bundling, if a certificate is configured.
Push-Location (Join-Path $Root 'apps/desktop')
try {
 $Config = @{}
 if ($CertificateThumbprint) {
  $Config = @{bundle=@{windows=@{certificateThumbprint=$CertificateThumbprint;digestAlgorithm='sha256';timestampUrl=$TimestampUrl;tsp=$true}}}
 }
 $Overlay = Join-Path $Root 'target/offline-build-config.json'
 $Config | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $Overlay
 npm run tauri -- build --bundles nsis --config $Overlay
 if ($LASTEXITCODE -ne 0) { throw 'Offline package build failed' }
} finally { Pop-Location }
$PackageDir = Join-Path $Root 'target/release/bundle/nsis'
$Installer = Get-ChildItem $PackageDir -Filter '*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (!$Installer) { throw 'Installer missing' }
if ($CertificateThumbprint) {
 signtool.exe verify /pa /all $Installer.FullName
 if ($LASTEXITCODE -ne 0) { throw 'Installer signature verification failed' }
 signtool.exe verify /pa /all (Join-Path $Root 'target/release/localmind-desktop.exe')
 if ($LASTEXITCODE -ne 0) { throw 'App signature verification failed' }
}
Get-FileHash $Installer.FullName -Algorithm SHA256 | Format-List
