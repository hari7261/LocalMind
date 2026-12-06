# LocalMind

Windows-first offline AI desktop workspace with Rust, Tauri v2, React, shadcn-style source-owned components, Framer Motion and SQLite.

Development branch: local GGUF registration, native llama.cpp subprocess, lexical document retrieval, persisted two-step read-only AI workflows. See [offline runtime](docs/OFFLINE_RUNTIME.md) for setup, current limits and required verification. See [roadmap](docs/ROADMAP.md) for full product scope. Not production-ready; no external AI API dependency. No model bundled.

The `feature/offline-android` branch adds a separate [Android app](apps/android/README.md) with a bundled model and a local build and verification workflow.
