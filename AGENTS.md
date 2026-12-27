# AGENTS.md — brawl-planner-rs

## Workspace Boundaries

This repository is a Cargo workspace (Rust Edition 2024, `rust-version = "1.89"`,
`resolver = "3"`). All workspace crates are `publish = false`.

- `crates/bs-core` — **strictly pure domain logic**. `[dependencies]` may contain
  only `serde` (with `derive`) and `thiserror`. No `tokio`, `reqwest`, `axum`,
  `clap`, `anyhow`, `chrono`, `rand`, or `std::fs`. No network, filesystem, clock,
  or environment access. All decisions must be deterministic.
- `crates/bs-data` — I/O, HTTP clients, and caching. Owns all external calls and
  persistence. May depend on `bs-core`; keeps adapters thin and testable.
- `crates/bs-cli` — thin `clap` binary named `bs`. It depends on `bs-core`
  (and `bs-data` when needed). `anyhow` is allowed only in `main()` for top-level
  error reporting; domain logic stays in `bs-core`.

Forbidden crates anywhere in the workspace: `chrono`, `polars`, `serde_yaml`,
`serde_yml`.

## Secret Hygiene

- API keys come from environment variables only: `BS_API_KEY` (never hard-coded,
  never logged, never committed).
- Never commit `.env` files, tokens, or captured responses containing credentials.
- `.gitignore` excludes `/target`, `.env`, `.cache/`, and `reports/`.

## Host Allowlist

Outbound HTTP from `bs-data` is restricted to these hosts only:

- `api.brawlstars.com`
- `bsproxy.royaleapi.dev`
- `api.brawlapi.com`

Reject any other host; redirects must not escape the allowlist.

## Verification Gates

Every change must pass all of the following before being considered complete:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo tree -p bs-core --edges normal --depth 1   # only serde + thiserror
grep -rn "std::fs" crates/bs-core/src/ && exit 1 || echo "bs-core fs-clean"
cargo run -p bs-cli                              # prints: bs workspace ready
```

Also verify there are zero `.unwrap()` / `.expect()` calls in `crates/*/src/`
outside `#[cfg(test)]` modules.
