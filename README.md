# LocalMind

LocalMind runs Gemma 3 1B IT on Android ARM64 and Windows x64. Both offline installers include the quantized chat model. Chat history and indexed documents stay on the device. Windows also includes an embedding model for document search.

## Install and use

Download the installer for your platform and extract it if it comes in a GitHub Actions ZIP. Actions downloads require a signed-in GitHub session. Check the commit and test status on the run that produced the installer.

| Platform | First run |
|---|---|
| Android ARM64 | Open the APK on your phone. Allow installation from that source if Android prompts. Leave about 840 MB free beyond the installed APK for model preparation. Open Chat and send a message. |
| Windows x64 | Run the offline EXE installer. Open Models and choose **Register included model**. For semantic document search, register the included BGE embedding model in Knowledge. |

On Android, open **Library**, import a local file, and choose **Ask document** or **Summary**. Expand a retrieved excerpt to check an answer against its source. The app accepts files up to 32 MB, including text, Markdown, CSV, PDF, DOCX and XLSX. Scanned PDFs use bundled Latin-script OCR. Long replies generate in chunks, and **Stop** saves the partial response.

## Updates and verification

Development APKs may use different signing keys between builds. If Android rejects an update, share any chats you need and keep the original documents before uninstalling. Uninstalling erases private app data. The default Windows test installer is unsigned.

The ARM64 package checks verify the signature, ABI, alignment and model checksum. Android installed-app tests use an x86_64 emulator in airplane mode. Windows CI exercises the installed desktop application and document fixtures. Check device compatibility and answer accuracy for your use, especially with unfamiliar identifiers, scanned documents and math.

[Android build and test instructions](apps/android/README.md) · [Windows build and test instructions](docs/OFFLINE_RUNTIME.md) · [GitHub Actions](https://github.com/hari7261/LocalMind/actions)
