# LocalMind for Android

LocalMind bundles a quantized Qwen3 0.6B model with the APK. After installing the APK, open the app and send a message to prepare the model and generate a response locally. The first run needs roughly 357 MB of free app storage in addition to the installed APK. Generation uses the CPU. Internet access is used for user-initiated model downloads. Chat and document processing run locally. App backup is disabled.

- **Chat** supports incremental responses, cancellation, and recent conversation context, formatted Markdown, and draft continuation. The engine automatically generates additional chunks for longer replies. Reopening an interrupted chat resumes its saved draft.
- **Library** imports UTF-8 TXT, Markdown and CSV, PDF (with bundled Latin-script OCR for scanned pages), DOCX, and XLSX through Android's local file picker. The 32 MB input limit also applies after opening the selected URI. Search uses SQLite FTS5. Document questions retrieve up to three excerpts and link to their indexed sections. Whole-document summaries process ordered sections in groups before synthesis.
- **History** saves conversations in the app's private SQLite database and supports deletion or explicit sharing through Android's share sheet.
- **Settings** controls CPU threads and the generation chunk size and optional model downloads.

The Android database is app-private and uses Android's storage sandbox. It does not use Windows' SQLCipher vault format. Embeddings, agent tools, workflows, schedules, graphs, and Windows backup compatibility are outside this Android implementation. Section numbers refer to indexed text chunks. They are independent of PDF page numbers.

## Build on a Linux host

Use Node 24, JDK 17, stable Rust with the `aarch64-linux-android` target, and the Android SDK command-line tools. Set `ANDROID_HOME` to the SDK path and `NDK_HOME` to its `ndk/28.2.13676358` directory.

```bash
sdkmanager 'platform-tools' 'platforms;android-36' 'build-tools;36.0.0' \
  'ndk;28.2.13676358' 'cmake;3.22.1'
rustup target add aarch64-linux-android
npm --prefix apps/android ci
cargo test --locked --manifest-path apps/android/src-tauri/Cargo.toml
scripts/android/prepare.sh
(cd apps/android && npm run tauri -- android build --ci --apk --split-per-abi --target aarch64)
```

Preparation checks the llama.cpp commit and model SHA-256, then puts the model and redistribution notices into the Android assets. Build downloads require network access. The packaged app includes everything required for local inference with the bundled model.

Use `scripts/android/sign-apk.sh` with the generated unsigned release APK, an output path, and a local development keystore path. Retain the keystore to install updates over this build. The default GitHub Actions build uses a fresh development key, so installing a later CI build may require removing a previous build first. Uninstalling deletes that installation's private data.

`scripts/android/verify-apk.sh <signed-apk>` checks the signature, APK alignment, ARM64-only native libraries, manifest permissions, model hash, and license files. The Android workflow publishes the signed ARM64 artifact after package validation and runs installed tests in airplane mode on a separate x86_64 APK. WebView automation is enabled only for the x86_64 APK built by CI. The workflow does not measure ARM64 handset latency, memory usage, thermal behavior, or compatibility across Android vendor builds.
