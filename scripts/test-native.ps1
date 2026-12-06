$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Fixture = Join-Path $Root 'target/test-models'
New-Item -ItemType Directory -Force -Path $Fixture | Out-Null
$Model = Join-Path $Fixture 'Qwen3-0.6B-Q8_0.gguf'
$Expected = '9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031'
if (!(Test-Path $Model)) {
  curl.exe --fail --location --retry 2 --max-time 600 --output $Model https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf
  if ($LASTEXITCODE -ne 0) { throw 'Fixture download failed' }
}
if ((Get-FileHash $Model -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Expected) { throw 'Model fixture digest mismatch' }
$env:LOCALMIND_TEST_ENGINE = Join-Path $Root 'apps/desktop/src-tauri/native/llama-completion.exe'
$env:LOCALMIND_TEST_MODEL = $Model
Set-Location $Root
cargo test -p localmind-desktop native_model_chat_and_cancel -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw 'Real inference smoke test failed' }

$env:LOCALMIND_TEST_PERSISTENT = Join-Path $Root 'apps/desktop/src-tauri/native/localmind-worker.exe'
cargo test -p localmind-desktop persistent_model_reuse -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw 'Persistent model smoke test failed' }

$Embedding = Join-Path $Fixture 'bge-small-en-v1.5-q8_0.gguf'
$EmbeddingHash = 'f046db1dc724cf4f6f0a0c5917e922823b73eb1d27b8f9a9c2797f7866974804'
if (!(Test-Path $Embedding)) {
 curl.exe --fail --location --retry 2 --max-time 300 --output $Embedding https://huggingface.co/ggml-org/bge-small-en-v1.5-Q8_0-GGUF/resolve/main/bge-small-en-v1.5-q8_0.gguf
 if ($LASTEXITCODE -ne 0) { throw 'Embedding fixture download failed' }
}
if ((Get-FileHash $Embedding -Algorithm SHA256).Hash.ToLowerInvariant() -ne $EmbeddingHash) { throw 'Embedding fixture digest mismatch' }
$env:LOCALMIND_TEST_EMBEDDING = $Embedding
cargo test -p localmind-desktop real_semantic_retrieval -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw 'Real semantic retrieval test failed' }
