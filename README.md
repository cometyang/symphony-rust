# symphony-rust

Rust rewrite scaffold inspired by `openai/symphony` architecture.

Features included:
- `WORKFLOW.md` config/prompt loading
- Poll-based orchestrator with bounded concurrency
- Per-issue isolated workspace management
- Agent subprocess execution (command-based)
- Retry with capped exponential backoff
- SQLite persistence for run history + webhook queue
- Axum API: `/health`, `/state`, `/webhook/linear`

## Run

```bash
cd symphony-rust
cargo run -- --workflow ./WORKFLOW.md
```

## Notes
This is a pragmatic phase scaffold, not full feature parity with the Elixir reference.
