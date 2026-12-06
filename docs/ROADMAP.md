# Implementation roadmap

Every phase requires real backend, UI integration, tests, documentation and passing Windows CI. Do not label any phase complete until its gates pass.

| Phase | Deliverable | Acceptance gate |
|---|---|---|
| 1 Foundation | Rust workspace, typed IPC, SQLite migrations, desktop UI, CI | Native build, restart persistence, invalid input and deletion tests, commit lockfiles, design-system integration |
| 2 Inference | isolated llama.cpp worker, GGUF import and integrity, CPU/RAM probes, streaming and cancellation | Real generation and offline verification on i3, crash recovery, measured memory and latency |
| 3 Chat | streaming persistence, model management, history and export | cancel/retry/restart, no mock responses |
| 4 Documents | PDF/DOCX/TXT/CSV/XLSX extraction and previews | malformed and oversized file tests |
| 5 Knowledge | embeddings, FTS5, hybrid retrieval, citations and incremental indexing | retrieval evaluation, index consistency |
| 6 Tools | typed schemas, native file tools, approval gates | traversal and reparse-point tests, deny arbitrary shell |
| 7 Agents | scoped tools, bounded execution, checkpoints and approvals | injection tests, timeouts and recovery |
| 8 Analytics | deterministic calculations, spreadsheet import/export, charts | known numerical fixtures |
| 9 Workflows | versioned DAGs, triggers, retries, persisted runs | idempotency, restart recovery |
| 10 Memory | scoped memory, deletion, context budgets | isolation and resource benchmarks |
| 11 Hardening | backups, encryption decisions, accessibility, SBOM, licences | security and performance gates |
| 12 Release | signed installer, licensed models, offline upgrades | air-gapped install, upgrade/rollback, uninstall |

## Phase 2 contract

Desktop process supervises a child inference worker through framed local IPC. No public HTTP listener. Load/unload/generate/cancel commands and token/progress/result/error events. Limit message sizes, concurrency, memory, and generation duration. Verify model paths and hashes, terminate stuck workers; no file or shell execution by model. Benchmark Qwen3 0.6B and 1.7B Q4 GGUF before choosing. Package worker and model separately until offline installation passes.
