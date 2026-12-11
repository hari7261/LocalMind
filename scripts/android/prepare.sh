#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
android="$root/apps/android"
app="$android/src-tauri/gen/android/app"
work="${LOCALMIND_ANDROID_BUILD_DIR:-$root/target/android}"
work="$(realpath -m "$work")"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
[[ -d "$sdk" ]] || { echo "Set ANDROID_HOME to an installed Android SDK." >&2; exit 1; }
ndk="${NDK_HOME:-$sdk/ndk/28.2.13676358}"
cmake="$sdk/cmake/3.22.1/bin/cmake"
[[ -f "$ndk/build/cmake/android.toolchain.cmake" && -x "$cmake" ]] ||
  { echo "Install Android NDK 28.2.13676358 and SDK CMake 3.22.1." >&2; exit 1; }

revision=fac2b1567e5ad734819fb2d30287d7e64721255d
llama="${LOCALMIND_LLAMA_SOURCE:-$work/llama.cpp}"
mkdir -p "$work"
if [[ ! -d "$llama/.git" ]]; then
  git clone --depth 1 --branch b13016 https://github.com/ggml-org/llama.cpp.git "$llama"
fi
if [[ "$(git -C "$llama" rev-parse HEAD)" != "$revision" ]] ||
   [[ -n "$(git -C "$llama" status --porcelain --untracked-files=no)" ]]; then
  echo "Expected a clean llama.cpp checkout at $revision." >&2
  exit 1
fi

model_name=gemma-3-1b-it-Q4_K_M.gguf
model_sha=8ccc5cd1f1b3602548715ae25a66ed73fd5dc68a210412eea643eb20eb75a135
model="${LOCALMIND_ANDROID_MODEL:-$work/$model_name}"
valid_model() { printf '%s  %s\n' "$model_sha" "$1" | sha256sum --status --check; }
if [[ ! -f "$model" ]]; then
  url=https://huggingface.co/ggml-org/gemma-3-1b-it-GGUF/resolve/f9c28bcd85737ffc5aef028638d3341d49869c27
  curl --fail --location --retry 3 --silent --show-error "$url/$model_name?download=true" -o "$model.partial"
  valid_model "$model.partial"
  mv "$model.partial" "$model"
fi
valid_model "$model" || { echo "Model SHA-256 mismatch." >&2; exit 1; }

assets="$app/src/main/assets/models"
mkdir -p "$assets"
# Keep a single model in incremental builds as well as clean CI builds.
rm -f "$assets/Qwen3-0.6B-Q4_K_M.gguf"
staging="$assets/.model.partial"
gzip -n -6 -c "$model" > "$staging"
mv -f "$staging" "$assets/$model_name.ggz"
rm -f "$assets/Qwen3-0.6B-Q3_K_S.gguf.ggz" "$assets/catalog.json"
cp "$llama/LICENSE" "$assets/llama.cpp-LICENSE.txt"
cp "$android/model/Gemma-LICENSE.txt" "$android/model/NOTICE.txt" "$assets/"

if [[ $# == 0 ]]; then set -- arm64-v8a; fi
for abi in "$@"; do
  case "$abi" in
    arm64-v8a|x86_64) ;;
    *) echo "Unsupported Android ABI $abi" >&2; exit 1 ;;
  esac
  build="$work/native-$abi"
  "$cmake" -S "$android/native" -B "$build" -G Ninja \
    "-DCMAKE_MAKE_PROGRAM=$sdk/cmake/3.22.1/bin/ninja" \
    "-DCMAKE_TOOLCHAIN_FILE=$ndk/build/cmake/android.toolchain.cmake" \
    "-DLOCALMIND_LLAMA_SOURCE=$llama" -DCMAKE_BUILD_TYPE=Release \
    "-DANDROID_ABI=$abi" -DANDROID_PLATFORM=android-26 -DANDROID_STL=c++_static \
    -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON
  "$cmake" --build "$build" --target localmind_engine --parallel "${LOCALMIND_BUILD_JOBS:-2}"
  destination="$app/src/main/jniLibs/$abi"
  mkdir -p "$destination"
  # Strip the packaged copy only. Keep symbols in the build tree for diagnostics.
  strip_tools=("$ndk"/toolchains/llvm/prebuilt/*/bin/llvm-strip)
  "${strip_tools[0]}" --strip-unneeded -o "$destination/liblocalmind_engine.so" "$build/liblocalmind_engine.so"
done
