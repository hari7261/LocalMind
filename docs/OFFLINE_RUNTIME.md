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
