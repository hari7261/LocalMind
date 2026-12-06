# Offline runtime branch

Implemented source: Qwen ChatML prompt formatting, local GGUF registration with SHA-256 and header checks, native llama-completion subprocess (no HTTP service), single-generation lease, cancellation and five-minute generation timeout, SQLite FTS5 lexical retrieval with chunk citations, and persisted configurable one-to-four-step read-only workflows and permission-scoped agents with search and checked integer arithmetic. Shadcn-style source-owned UI primitives, Tailwind v4 and Framer Motion with reduced-motion support.

## Windows setup
Run `./scripts/build-engine.ps1` from PowerShell on a machine with CMake, Git and MSVC Build Tools. Then `cd apps/desktop; npm install; npm run tauri -- build --bundles nsis`. Build dependencies require internet. Runtime uses no cloud model API. Register an existing trusted Qwen instruct GGUF by entering the full local path. No model is bundled. No claims of compatibility until tested.

## Required checks before merging or releasing
- CI must pass storage and desktop tests, frontend build, native build and installer creation.
- Install on clean Windows x64; confirm resource directory contains native binary; test real Qwen 0.6B/1.7B GGUF output and cancellation; capture offline network traffic. CLI arguments and output cleanliness must be tested with the pinned build. Verify non-AVX compatibility and i3 RAM use.
- Validate restart, migrations from v1, concurrent requests, cancellation, model changes, oversized files, invalid inputs, and prompt injection. Model hashes detect changes, not provenance or malicious files.
- Native subprocess inherits user privileges and is not OS-sandboxed; memory limits, process-tree cleanup, application-exit cleanup, single-instance locking and crash-safe prompt temp-file cleanup are still required.
- No token streaming yet; model reloads each request. Full hashing on each generation costs disk I/O. Only lexical retrieval; no embedding model. Text PDF/DOCX/XLSX and UTF-8 extraction are implemented in a separate bounded-duration process; no OCR, semantic RAG, write tools, workflow graph, scheduling or visual builder. Parser process still needs OS-level memory and privilege limits; malformed PDF/Office files and real desktop IPC require testing. Agents use strict JSON actions with at most three allowed read-only tool calls and one final response; model compliance must be measured. Workflows are linear, not DAGs.
- Source excerpts remain in conversation history even when an indexed document is deleted. Database is plaintext; backup, encryption, licence audit, code signing and lockfiles remain release gates. No production-ready claim.

## Production-hardening increment
- Chat streams native stdout snapshots through typed desktop events. Generation still reloads the model per request; no persistent model cache yet.
- Windows job objects impose memory/process count limits and kill child processes on host close. There is a brief spawn-to-assignment race and no filesystem/network privilege sandbox.
- Consistent encrypted backup/export verification and same-schema restoration with a pre-restore encrypted recovery backup; single-instance database lock. Live SQLite and temporary snapshot files are plaintext; scratch data can survive abnormal termination. Encryption at rest for the live DB is still pending.
- Native mean-pooled embeddings and bounded hybrid retrieval: explicit model selection, up to 1000 chunks per model, 64 new chunks per indexing action, and separate lexical mode. The real embedding-model test and index coverage/quality evaluation remain release gates. Agent/workflow retrieval remains lexical.
- Windows OCR for PNG/JPEG and explicit scanned PDF import, depending on installed Windows OCR language packs. Limited to 20 PDF pages, bounded worker duration and memory. No guarantee all languages are available offline.
- No signed installer or bundled commercial models yet. Visual DAG builder, scheduling, persistent model loading, full live-database encryption, OS privilege isolation and clean-machine UI E2E remain pending.

## Offline package and signing
The manual Offline Windows Package workflow compiles the native workers, downloads the same verified Qwen smoke-test fixture at build time, bundles its license and provenance, and builds an unsigned full installer. No external model download is required after installation. In Models, select Register included model. This does not bundle an embedding model or OS OCR language packs.
For commercial signing, run scripts/package-offline.ps1 with -CertificateThumbprint set to a valid code-signing certificate in the Windows certificate store; the script uses Windows SDK SignTool, signs the native workers and installer, and verifies Authenticode. A real certificate, trusted timestamp service, signed build and clean-machine install remain external release gates. Signing requires internet at build time, not at runtime.

### Workflow schedules
Persisted one-time or recurring schedules use the local system clock, stored as Unix seconds. Recurrences are bounded to 15 minutes–7 days. A single scheduler polls only while LocalMind runs, acquires the shared runtime lease, atomically records a run and advances the schedule, and coalesces missed intervals. Interrupted jobs are marked interrupted on startup; they are not silently repeated. There is no OS background service, no graph branching or visual DAG builder yet. Scheduling and restore interaction require integration testing.
