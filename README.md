# LocalMind

Windows-first offline AI desktop workspace. Rust + Tauri v2 + React/TypeScript + bundled SQLite. No external inference APIs, remote database, or account requirement.

## Status: Phase 1 foundation (native build not yet verified)

Actual SQLite-backed conversation creation, listing, renaming, deletion, and prompt storage; typed IPC, migrations, basic device diagnostics, error states, packaging and CI. No inference engine or model is bundled yet. This is not a production release. shadcn/ui and Framer Motion remain pending.

## Development (Windows x64)
Install Rust stable MSVC, Node.js 22, Visual Studio Build Tools with Desktop development with C++, and WebView2. See https://v2.tauri.app/start/prerequisites/ .

    cargo test -p localmind-storage
    cd apps/desktop
    npm install
    npm run tauri -- dev

Build unsigned development installer:

    npm run tauri -- build --bundles nsis

Output: target/release/bundle/nsis/ relative to workspace root. Offline WebView2 installation is configured; no model is bundled. Dependency resolution needs internet. Commit generated Cargo.lock and package-lock.json after successful resolution, then use locked installs.

Local data resides in workspace.sqlite under the app data directory. Current history queries return up to 500 recent entries. Deletion is not forensic erasure. Backup, encryption, pagination and offline runtime verification remain pending.

See [roadmap](docs/ROADMAP.md) and [security](docs/SECURITY.md).
