$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Work = Join-Path $Root 'target/llama-native'
$Source = Join-Path $Work 'src'
$Build = Join-Path $Work 'build-localmind'
$Destination = Join-Path $Root 'apps/desktop/src-tauri/native'
New-Item -ItemType Directory -Force -Path $Work,$Destination | Out-Null
if (!(Test-Path $Source)) {
  git clone --depth 1 --branch b13016 https://github.com/ggml-org/llama.cpp.git $Source
  if ($LASTEXITCODE -ne 0) { throw 'llama.cpp checkout failed' }
}
git -C $Source describe --tags --exact-match
if ($LASTEXITCODE -ne 0) { throw 'Expected pinned llama.cpp tag' }
$Tag = git -C $Source describe --tags --exact-match
if ($Tag -ne 'b13016') { throw 'Unexpected llama.cpp version' }
# The offline native executables are launched with System32-only PATH. Do not
# depend on the runner's OpenSSL installation or a separate MSVC redistributable.
cmake -S (Join-Path $Root 'native/worker') -B $Build -A x64 "-DLOCALMIND_LLAMA_SOURCE=$Source" '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded$<$<CONFIG:Debug>:Debug>' -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_AVX2=OFF -DGGML_AVX512=OFF -DGGML_FMA=OFF -DGGML_F16C=OFF -DGGML_AVX=OFF -DGGML_OPENMP=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_COMMON=ON -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_APP=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=ON -DLLAMA_BUILD_TOOLS=ON
if ($LASTEXITCODE -ne 0) { throw 'llama.cpp configuration failed' }
cmake --build $Build --config Release --target localmind-native-all --parallel 2
if ($LASTEXITCODE -ne 0) { throw 'llama.cpp build failed' }
$Exe = Get-ChildItem $Build -Recurse -Filter 'llama-completion.exe' | Select-Object -First 1
if (!$Exe) { throw 'Native engine executable not found' }
Copy-Item $Exe.FullName (Join-Path $Destination 'llama-completion.exe') -Force
$Embedding = Get-ChildItem $Build -Recurse -Filter 'llama-embedding.exe' | Select-Object -First 1
if (!$Embedding) { throw 'Embedding engine executable not found' }
Copy-Item $Embedding.FullName (Join-Path $Destination 'llama-embedding.exe') -Force
$Worker = Get-ChildItem $Build -Recurse -Filter 'localmind-worker.exe' | Select-Object -First 1
if (!$Worker) { throw 'Persistent worker executable not found' }
Copy-Item $Worker.FullName (Join-Path $Destination 'localmind-worker.exe') -Force
Copy-Item (Join-Path $Source 'LICENSE') (Join-Path $Destination 'llama.cpp-LICENSE.txt') -Force
& (Join-Path $Destination 'llama-completion.exe') --help
if ($LASTEXITCODE -ne 0) { throw 'Native engine smoke check failed' }
