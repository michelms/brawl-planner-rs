# brawl-planner-rs

A Rust workspace for Brawl Stars account planning: rank the next actionable
upgrades, recommend ready-now brawlers per map/mode, cross-reference the live
event rotation with an editable meta catalog, and serve the same API as a native
Axum web app or a Cloudflare Worker (Wasm).

> **Supercell Fan Content Policy:** This content is not affiliated with,
> endorsed, sponsored, or specifically approved by Supercell and Supercell is
> not responsible for it. See Supercell's Fan Content Policy.

## Workspace architecture

| Crate | Role |
|---|---|
| `crates/bs-core` | Pure, deterministic domain logic: tag normalization, meta catalog validation, upgrade ranking, map recommendations. Dependencies are **only** `serde` and `thiserror`; no filesystem, network, clock, environment, or async/HTTP access. |
| `crates/bs-data` | I/O, HTTP clients, disk cache, DTOs/parsers, host allowlists, and icon handling. `default = ["native"]` enables native-only `reqwest`/`tokio` clients, `DiskCache`, and filesystem loaders; `--no-default-features` exposes the portable surface (DTOs, JSON/TOML parsers, URL/allowlist validators, `parse_meta_catalog`, `parse_retry_after_secs`, magic-byte image sniffing) for `wasm32` without `reqwest` or `tokio`. |
| `crates/bs-api` | Axum 0.8 web UI + JSON API (`/api/v1/*`), in-memory player/events/icon caches, embedded static assets, security headers, and native per-IP rate limiting. |
| `crates/bs-cli` | Thin `clap` binary named `bs` for planning, map picks, active events, roster sync, tier application, and serving the web app. |
| `crates/bs-worker` | Cloudflare Workers Free (Wasm) port of the `bs-api` routes. Reuses `bs-core` and `bs-data` with `default-features = false`; `worker::Fetch` replaces `reqwest` with manual redirect-hop checks. Embeds `content/meta.toml` via `include_str!` + `OnceLock` (parsed once per isolate) and uses Workers Cache (`[cache] enabled = true`) with **zero KV/D1 bindings**. |

Outbound HTTP is restricted by `bs-data` host allowlists: `api.brawlstars.com`
and `bsproxy.royaleapi.dev` (game API), `api.brawlapi.com` (brawler metadata),
and `cdn.brawlify.com` (brawler icons). Redirects are re-validated per hop (max
5 hops), icon downloads are capped at 512 KiB and magic-byte sniffed
(PNG/WebP/JPEG), and `BS_API_KEY` is never logged or included in errors.

Worker-specific build/deploy details are also in
[`crates/bs-worker/README.md`](crates/bs-worker/README.md).

## Local quickstart

Requires **Rust 1.91+** (workspace MSRV, matching `worker 0.10.0`).

```bash
rustup toolchain install 1.91.0   # or newer stable
cp .env.example .env
# Edit .env and set BS_API_KEY=<your Brawl Stars developer API key>
cargo run -p bs-cli -- serve
# or, after `cargo install --path crates/bs-cli`:
bs serve
```

The native server listens on `127.0.0.1:8501` by default and serves both the web
UI and `/api/v1/*`. `.env` is read without mutating the process environment;
non-empty environment variables override `.env`. The default API base URL is
`https://bsproxy.royaleapi.dev/v1`; when using that proxy, whitelist IP
`45.79.218.79` in the [Brawl Stars developer portal](https://developer.brawlstars.com)
and create a developer API key there.

| Env var | Purpose |
|---|---|
| `BS_API_KEY` | Developer API key, sent as `Authorization: Bearer <key>` to allowlisted game API hosts. Never commit it or put it in `[vars]`. |
| `BS_API_BASE_URL` | Optional game API base URL. Defaults to `https://bsproxy.royaleapi.dev/v1`; also settable via `--base-url`. Must pass the HTTPS host allowlist. |
| `BS_ALLOWED_ORIGINS` | Optional comma-separated CORS origins for `bs serve` (non-wildcard, GET/HEAD, `Content-Type`). Empty means no CORS layer. |

Offline fixture flags (`--player-json`, `--events-json`, `--brawlers-json`) do
not require `BS_API_KEY`.

## CLI reference (`bs`)

Common flags accepted by `plan`, `maps`, `active`, `sync-roster`, and `serve`:

| Flag | Default | Notes |
|---|---|---|
| `--meta <PATH>` | `content/meta.toml` | Meta catalog TOML path. |
| `--env-file <PATH>` | `.env` | Optional `.env` file loaded without mutating process env. |
| `--cache-dir <PATH>` | `.cache` | Atomic HTTP disk cache directory. |
| `--base-url <URL>` | `BS_API_BASE_URL` / proxy default | Game API base URL. |
| `--refresh` | off | Bypass fresh disk cache entries. |
| `--format <table\|json\|md>` | `table` | Report output format. |

| Subcommand | Specific flags |
|---|---|
| `bs plan` | `--tag <TAG>` or `--player-json <PATH>` (one required); `--coins <U32>`, `--pp <U32>`, `--coin-weight <F64>` (default `1.0`), `--pp-weight <F64>` (default `2.0`), `--no-buffies`, `--rated-only`, `--top <N>` (default `15`; `0` shows all). |
| `bs maps` | `--tag <TAG>` or `--player-json <PATH>` (one required); `--mode <MODE>`, `--top <N>` (default `3`), `--active-only`, `--events-json <PATH>` (offline rotation fixture for `--active-only`). |
| `bs active` | `--events-json <PATH>` (optional offline rotation fixture). |
| `bs sync-roster` | `--brawlers-json <PATH>` (optional offline `/brawlers` fixture), `--write` (append missing official brawlers as unrated placeholders). |
| `bs apply-tiers` | `--meta <PATH>` (default `content/meta.toml`), `--input <PATH>` (plain-text tier list, required), `--source <LABEL>` (required), `--date <YYYY-MM-DD>` (required), `--write` (write atomically instead of dry-run). Does not take the common flags. |
| `bs serve` | Common flags plus `--host <HOST>` (default `127.0.0.1`), `--port <PORT>` (default `8501`). |

Example with a neutral placeholder tag:

```bash
bs plan --tag '#YOURTAG' --coins 50000 --pp 20000 --top 10
```

## HTTP API

All responses carry these security headers (native and Worker):

- `Content-Security-Policy: default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'`
- `X-Content-Type-Options: nosniff`
- `X-Frame-Options: DENY`
- `Referrer-Policy: no-referrer`

Native `bs-api` applies them via middleware to every response and limits
request bodies to 64 KiB. In `bs-worker`, `crates/bs-worker/public/_headers`
carries them for Workers Static Assets only; the Worker explicitly attaches the
same headers on every Worker-served route (`/api/v1/*`, `/favicon.ico`, and
errors).

| Route | Method | Params | Response / cache |
|---|---|---|---|
| `/` | GET | — | `text/html; charset=utf-8` (`web/index.html`). |
| `/styles.css` | GET | — | `text/css; charset=utf-8` (`web/styles.css`). |
| `/app.js` | GET | — | `application/javascript; charset=utf-8` (`web/app.js`). |
| `/favicon.svg` | GET | — | `image/svg+xml; charset=utf-8`, `Cache-Control: public, max-age=86400`. |
| `/favicon.ico` | GET | — | `204 No Content`. |
| `/api/v1/health` | GET | — | JSON: `status`, `service`, `meta_brawler_count`, `meta_map_count`, `player_cache_ttl_secs` (180), `events_cache_ttl_secs` (300), `disclaimer`. Worker: `Cache-Control: no-store`. |
| `/api/v1/brawlers/metadata` | GET | — | JSON `{brawlers, count, source}` from BrawlAPI; `Cache-Control: public, max-age=86400` (Worker; native also sets it) and 86400 s in-memory TTL. |
| `/api/v1/brawlers/{id}/icon` | GET | path `id: u64` | Non-numeric `id` -> 400 `bad_request`; `id == 0` or missing -> 404 `not_found`. Magic-byte sniffed `image/png`, `image/webp`, or `image/jpeg`; `Cache-Control: public, max-age=86400` on hit, `max-age=3600` on 404/miss in Worker (in-memory hit 86400 s / miss 3600 s in native). |
| `/api/v1/events/active` | GET | — | JSON `{events, cached_at_epoch_secs, disclaimer}` with grouped event windows and `in_meta`; Worker `Cache-Control: public, max-age=300` (native memory TTL 300 s). |
| `/api/v1/players/{tag}/plan` | GET | query: `coins` (u32), `pp` (u32), `coin_weight` (f64, default 1.0), `pp_weight` (f64, default 2.0), `include_buffies` (bool, default true), `include_unrated` (bool, default true), `top` (usize, default 0 = all, max 250) | JSON plan response with `player`, `meta_brawler_count`, `budget`, `rated_count`, `unrated_count`, `total_steps`, `recommendations`, `disclaimer`. Worker `Cache-Control: public, max-age=180` (native memory TTL 180 s). Weights must be finite and non-negative. |
| `/api/v1/players/{tag}/maps` | GET | query: `mode` (case-insensitive trimmed filter), `top` (usize, default 3, range 1..=10), `active_only` (bool, default false) | JSON maps response with `player`, `active_only`, `mode_filter`, `maps`, `disclaimer`. Worker `Cache-Control: public, max-age=180` (native memory TTL 180 s). |

Errors are sanitized JSON (`{"error": "...", "code": "..."}`): `invalid_tag`
(400), `bad_request` (400), `player_not_found` (404), `not_found` (404),
`rate_limited` (429 with `Retry-After`), `upstream_auth_failed` (502),
`upstream_unavailable` (502), `internal_error` (500); the Worker also returns
`method_not_allowed` (405).

**Rate limiting differences:** the native `bs-api` server applies a
`tower_governor` in-memory per-IP limiter (burst `30` requests per `300 ms`
window) to `/api/v1/events/active`, `/api/v1/players/{tag}/plan`, and
`/api/v1/players/{tag}/maps` only; other routes are ungoverned. That in-memory
limiter does not share state across stateless Workers isolates. On Cloudflare,
Workers Cache (`[cache] enabled = true`) absorbs repeat hits using the
`Cache-Control` TTLs above; if exposed publicly later, add Cloudflare edge rate
limiting rather than an in-isolate counter. No KV or D1 is required.

## Meta catalog workflow

`content/meta.toml` is the editable meta catalog: currently **111 brawlers**
and **4 maps**, with the source header:

```toml
# Meta tiers source: KairosTime V54 (+ Ruby, Rey, Thunder Frogs S) (2026-11-15)
```

Brawler names are normalized to canonical Title Case (official API names arrive
uppercase), tier ratings carry scores in `[0.0, 1.0]`, and map entries reference
brawler pick scores. Keep the catalog valid; `bs-core` validates it whenever it
is loaded.

```bash
# Dry-run: diff official /brawlers against the catalog, then append placeholders
bs sync-roster
bs sync-roster --write

# Dry-run: preview tier updates from a plain-text tier list, then write atomically
bs apply-tiers --input tiers.txt --source "KairosTime V54" --date 2026-11-15
bs apply-tiers --input tiers.txt --source "KairosTime V54" --date 2026-11-15 --write
```

`bs apply-tiers` updates the header source/date comment; `bs sync-roster --write`
appends missing official brawlers as unrated placeholders.

## Cloudflare Workers Free deployment

Prerequisites:

- Rust 1.91+ and the Wasm target: `rustup target add wasm32-unknown-unknown`
- A **native Linux Node.js LTS** inside WSL2 (install via nvm/fnm/NodeSource and
  verify `command -v node` / `command -v npm` resolve under `/home/...`; avoid
  `/mnt/c/Program Files/nodejs/npm` Windows interop)
- `worker-build` on `PATH` (matching the `worker` crate; `cargo install worker-build`)
- Wrangler `4.69.0+` (for example `npm install -g wrangler`); confirm with
  `wrangler --version` (or `npx wrangler --version`)

Deploy from the `crates/bs-worker` directory:

```bash
cd crates/bs-worker
worker-build --release
wrangler login
wrangler secret put BS_API_KEY
wrangler deploy
wrangler tail
```

- `worker-build --release` compiles the crate to `wasm32-unknown-unknown` and
  emits the Worker bundle (Wasm optimized with `-O`; no `strip = true`).
- `wrangler.toml` lives at `crates/bs-worker/wrangler.toml`: `name = "brawl-planner"`,
  `main = "build/worker/shim.mjs"`, `compatibility_date = "2026-12-28"`,
  `workers_dev = true`, `preview_urls = false`, `[build] command =
  "worker-build --release"`, `[assets] directory = "./public"`, `[cache] enabled =
  true`, and `[vars] BS_API_BASE_URL = "https://bsproxy.royaleapi.dev/v1"`.
- `BS_API_KEY` is stored only as a Worker secret via `wrangler secret put`; it
  is never placed in `wrangler.toml` `[vars]`. There are no KV or D1 bindings.
- The deployed URL is `https://brawl-planner.<your-subdomain>.workers.dev`
  (health check: `.../api/v1/health`; player example:
  `.../api/v1/players/%23YOURTAG/plan`).
- `wrangler tail` streams production logs; `wrangler deploy` and `wrangler tail`
  are run from `crates/bs-worker` so Wrangler finds the local config.

`crates/bs-worker/public/` mirrors `crates/bs-api/src/web/` (plus
`public/_headers` for Static Assets) and must be kept in sync when UI files are
edited. CI enforces this with a recursive diff.

## Testing and verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bs-data --no-default-features --target wasm32-unknown-unknown
cargo test -p bs-data --no-default-features
cargo tree -p bs-core --edges normal --depth 1 --color never   # only serde + thiserror
cd crates/bs-worker && worker-build --release
```

CI (`.github/workflows/ci.yml`) runs the formatting, clippy, workspace tests,
portable `bs-data` wasm check/tests, `bs-core` dependency purity check,
`bs-data --no-default-features` tree check (no `reqwest`/`tokio`), a DOM-sink
grep on both web asset directories, and the static asset drift diff.
