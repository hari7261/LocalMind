# Current security boundaries

- SQLite opened only in Rust; parameterized queries and input limits.
- No filesystem, shell, HTTP or updater plugin. Restrictive CSP. Custom command authorization and OS sandboxing require further testing.
- User content rendered as React text, not HTML. No AI or external provider requests in foundation.
- SQLite is plaintext. Same-account processes may read it. Deletion is logical, not secure erasure.
- Verify offline operation via runtime traffic capture, clean-machine testing, dependency review and signed release validation.
- Repository is public as created by its owner. Never commit user documents, models, databases, credentials or signing secrets. Commercial licensing remains undecided.
