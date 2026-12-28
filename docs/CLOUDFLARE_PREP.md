# Cloudflare Workers Free Readiness Audit & `bs-data` Feature-Gate Plan

Status: planning document only. No code, manifests, or content files were changed
by the commit that adds this file. Branch: `chore/cloudflare-prep`.

Scope of this document:

1. Record the verified `wasm32-unknown-unknown` baseline.
2. Define the minimal `default = ["native"]` feature seam for `bs-data` so a
   future `crates/bs-worker` can depend on it with `default-features = false`.
3. Blueprint `crates/bs-worker` (Rust -> Wasm on Cloudflare Workers Free) with
   full route parity against `bs-api`.
4. Capture secrets, upstream egress, release-profile, and toolchain notes.

---

## 1. Verified `wasm32-unknown-unknown` Baseline

Checks already executed against the current `main` (HEAD `105ee69`):

| Command | Result | Details |
|---|---|---|
| `cargo check -p bs-core --target wasm32-unknown-unknown` | **PASS** | `9.64s`, zero errors. Runtime deps are `serde`, `thiserror`, and their proc-macros only. `bs-core` is pure domain logic with no I/O. |
| `cargo check -p bs-data --target wasm32-unknown-unknown` | **FAIL** | `8` errors, all from native-only `reqwest v0.13.5` APIs. |

The 8 `bs-data` errors (all `reqwest` native-only APIs):

1. `crates/bs-data/src/brawl_client.rs:6` — unresolved `reqwest::redirect` (`Policy`)
2. `crates/bs-data/src/brawlapi_client.rs:7` — unresolved `reqwest::redirect` (`Policy`)
3. `crates/bs-data/src/brawlapi_client.rs:657` — missing `Response::chunk()`
4. `crates/bs-data/src/brawl_client.rs:206` — missing `reqwest::Error::is_connect()`
5. `crates/bs-data/src/brawl_client.rs:282` — missing `ClientBuilder::connect_timeout()`
6. `crates/bs-data/src/brawlapi_client.rs:437` — missing `reqwest::Error::is_connect()`
7. `crates/bs-data/src/brawlapi_client.rs:498` — missing `ClientBuilder::connect_timeout()`
8. `crates/bs-data/src/brawlapi_client.rs:514` — missing `ClientBuilder::connect_timeout()`

### The `std::fs` / clock stub trap

`std::fs` usage in `crates/bs-data/src/cache.rs` (`DiskCache`) and
`crates/bs-data/src/meta_loader.rs` (`load_meta_catalog`) **compiles** for
`wasm32-unknown-unknown` (stubs exist in `std`) but is unsupported at runtime:
calls panic or fail. The same applies to `std::time::SystemTime::now()`
(`current_epoch_secs` in `cache.rs`, `now_epoch_secs` in `bs-api/src/cache.rs`),
which returns a stub/unavailable clock on wasm32-unknown-unknown. Do not treat a
passing `cargo check` for `bs-data` as proof of wasm runtime safety. The Worker
must not link `DiskCache`, `load_meta_catalog`, or any `SystemTime`-based
helper; those modules must be gated behind `feature = "native"`.

---

## 2. `bs-data` Pure-vs-Native Split and Feature-Gate Plan

### 2.1 Classification (verified from source)

**Pure portable** (no network, no filesystem, no clock; safe on wasm32):

- `crates/bs-data/src/dto.rs` — all DTOs (`PlayerDto`, `BrawlersListDto`,
  `EventRotationItemDto`, `BrawlerInfoDto`, `EventWindowDto`, `GroupedEventDto`,
  `Buffy` types, etc.) and pure helpers such as `deduplicate_events`,
  `normalize_brawler_name`.
- `crates/bs-data/src/error.rs` — `DataError` (`thiserror` only; `serde_json::Error`
  and `toml::de::Error` are wasm-safe).
- `crates/bs-data/src/cache.rs` — **only** `validate_cache_key` (string validation).
- `crates/bs-data/src/meta_loader.rs` — TOML parsing/normalization/validation
  logic. Today it is fused into `load_meta_catalog(path: &Path)`; extract a pure
  `parse_meta_catalog(contents: &str) -> Result<MetaCatalog, DataError>` that the
  Worker can call on an embedded `include_str!` and the native loader can reuse.
- `crates/bs-data/src/brawl_client.rs`:
  - `BRAWL_HOST_ALLOWLIST`
  - `validate_base_url`, `validate_redirect_url` (private `validate_allowed_url`)
  - `build_player_url`
  - private `build_endpoint_url` (should become `pub` or a shared pure helper)
  - `parse_error_reason` (private) and `map_status_error_with_body`,
    `map_status_error` (sanitized 403/404/429/other mapping)
  - `parse_player_json`, `parse_brawlers_json`, `parse_events_rotation_json`
- `crates/bs-data/src/brawlapi_client.rs`:
  - `BRAWLAPI_HOST_ALLOWLIST`, `BRAWL_CDN_HOST_ALLOWLIST`, `MAX_ICON_BYTES`
  - `MapModeDescriptor`, `BrawlApiClassDto`, `BrawlApiRarityDto`,
    `BrawlerMetadataDto`, `BrawlApiBrawlerDto` and private payload structs
  - `validate_base_url`, `validate_redirect_url`, `validate_icon_url`,
    `validate_icon_redirect_url` (private `validate_cdn_url`)
  - private `build_endpoint_url`
  - `parse_brawlapi_brawlers_json` (and private `parse_brawlapi_brawlers_value`)
  - `parse_brawlapi_maps_json`
  - `extract_brawler_metadata_map`, `select_brawler_icon_url`
  - `detect_image_content_type` (magic-byte PNG/WebP/JPEG sniffing)

**Native-only** (HTTP client, disk cache, wall clock, timeouts, redirects):

- `crates/bs-data/src/cache.rs` — `DiskCache`, `CacheEnvelope`, `current_epoch_secs`.
- `crates/bs-data/src/meta_loader.rs` — `load_meta_catalog(path: &Path)` (`std::fs`).
- `crates/bs-data/src/brawl_client.rs`:
  - `BrawlClientConfig` (`PathBuf` cache dir), `BrawlClient` (`reqwest::Client`,
    `DiskCache`), `new` (custom redirect `Policy`, `connect_timeout`),
    `fetch_player`, `fetch_brawlers`, `fetch_event_rotation`, `fetch_bytes`
    (`tokio::time::timeout`), `parse_retry_after` (takes `reqwest::header::HeaderMap`),
    `sanitize_reqwest_error` (`is_connect`, etc.), timeout constants
    (`CONNECT_TIMEOUT_SECS`, `REQUEST_TIMEOUT_SECS`, `OUTER_TIMEOUT_SECS`),
    `MAX_REDIRECT_HOPS`.
- `crates/bs-data/src/brawlapi_client.rs`:
  - `BrawlApiClientConfig`, `BrawlApiClient` (`reqwest::Client` + CDN client +
    `DiskCache`), `new` (custom redirect loops, `connect_timeout` x2),
    `fetch_maps`, `fetch_brawlers`, `fetch_brawler_metadata`,
    `fetch_brawler_icon_urls`, `fetch_icon_bytes` (`Response::chunk()` streaming
    with `MAX_ICON_BYTES` bound), `parse_retry_after`-equivalent handling is not
    present here, `sanitize_reqwest_error`, timeout constants, `MAX_REDIRECT_HOPS`.

### 2.2 Notes for moving/exposing pure helpers

- **URL type dependency:** every pure validator currently takes/returns
  `reqwest::Url` (a re-export of `url::Url`). With `reqwest` optional and
  disabled, those validators would not compile. Plan: add `url = "2"` as a
  direct, non-optional dependency of `bs-data` (same crate/type `reqwest`
  re-exports, no duplicate types) and use `url::Url` in pure helpers. The
  future `bs-worker` still needs its own **manual** redirect-hop enforcement
  using the exposed `validate_redirect_url` / `validate_icon_redirect_url`
  helpers, because `worker::Fetch` does not run `reqwest::Policy`.
- **`parse_retry_after`:** currently keyed to `reqwest::HeaderMap`. Add a pure
  `parse_retry_after_secs(value: &str) -> Option<u64>` helper usable by the
  Worker against `worker::Headers`, and have the native code call it.
- **`MAX_REDIRECT_HOPS` and timeout constants:** export as `pub const` (or keep
  a shared `limits` module) so the Worker matches the existing `5`-hop limit and
  timeout policy (Worker `Fetch` uses AbortSignal/timeouts instead of
  `reqwest` connect timeouts).
- **`build_endpoint_url` / `validate_allowed_url` duplication:** the two
  modules duplicate the URL allowlist logic. Optional cleanup: move a shared
  pure `validate_allowed_url(url, raw, allowlist, require_no_query_fragment,
  allow_ports)` into a pure submodule (e.g. `allowlist.rs`) and re-export it.
  Reuse `bs-data`'s existing `DataError::DisallowedHost` variants unchanged.
- **`lib.rs` re-exports:** gate only native items, e.g.
  `#[cfg(feature = "native")] pub use brawl_client::{BrawlClient, BrawlClientConfig};`,
  same for `BrawlApiClient*`, `DiskCache`, `current_epoch_secs`,
  `load_meta_catalog`. Keep pure re-exports unconditional. Module declarations
  become `pub mod ...` if the pure helpers stay in the same files (with items
  individually gated) or split native code into `brawl_client/native.rs`.

### 2.3 Proposed `bs-data` Cargo feature list

```toml
[features]
default = ["native"]
native = ["dep:reqwest", "dep:tokio"]
```

Dependency changes (future code change, **not** part of this commit):

- `reqwest.workspace = true` -> `optional = true`
- `tokio.workspace = true` -> `optional = true`
- add `url = "2"` (non-optional; pure URL validation, replaces `reqwest::Url`
  in pure paths)
- unchanged, always on: `bs-core`, `serde`, `serde_json`, `toml`, `thiserror`

Usage in `crates/bs-worker/Cargo.toml`:

```toml
bs-core = { path = "../bs-core" }
bs-data = { path = "../bs-data", default-features = false }
```

Under `default-features = false`, `bs-data` pulls no `reqwest`, no `tokio`, no
HTTP/TLS stack, and exposes only DTOs, parsers, URL/allowlist validators,
error mapping, image magic-byte sniffing, and the pure meta TOML parser.

---

## 3. `bs-worker` Architecture Blueprint

Target: `crates/bs-worker` — Rust -> Wasm via the `worker` crate + `worker-build`
+ Wrangler `4.69.0+` (Workers Free plan). Direct reuse of `bs-core` and the pure
`bs-data` surface; `worker::Fetch` replaces `reqwest`.

### 3.1 Request pipeline and safety invariants to preserve

- **Direct `bs-core` reuse:** `normalize_player_tag`, `encode_tag_for_url`,
  `rank_upgrades`, `recommend_by_map_mode`, `validate_meta_catalog`,
  `MetaCatalog`, `PlayerProfile`, `UpgradeConfig`, etc. All are already
  wasm32-clean.
- **HTTPS host allowlists:** reuse `BRAWL_HOST_ALLOWLIST`
  (`api.brawlstars.com`, `bsproxy.royaleapi.dev`), `BRAWLAPI_HOST_ALLOWLIST`
  (`api.brawlapi.com`), `BRAWL_CDN_HOST_ALLOWLIST` (`cdn.brawlify.com`) via the
  pure validators. Reject non-HTTPS, userinfo, non-allowlisted hosts, and
  (for base URLs/icons) query strings/fragments/explicit ports, matching today's
  semantics.
- **Manual redirect hop checks:** `worker::Fetch` follows redirects only when
  configured; either disable automatic redirects (preferred) or use
  `redirect::Policy::none()` and implement the loop manually: max `5` hops
  (`MAX_REDIRECT_HOPS`), validate every `Location` target against the same pure
  allowlist validator before issuing the next fetch, each hop counts toward
  Worker subrequest limits. Never follow cross-host redirects outside an
  allowlist.
- **Magic-byte image sniffing:** after fetching icon bytes from
  `cdn.brawlify.com`, enforce `MAX_ICON_BYTES` (512 KiB, streaming or
  `ArrayBuffer` length check after fetch) and `detect_image_content_type`;
  return 404 on missing, 502 on upstream failure; never reflect upstream bodies.
- **Sanitized 502 errors:** reuse `map_status_error_with_body` for the game API
  (403 reason disambiguation without leaking body text; 404; 429 with
  `Retry-After`; other statuses) and map transport/allowlist failures to
  `ApiError`-equivalent sanitized JSON (`upstream_unavailable` /
  `upstream_auth_failed`, 502). Secrets (`BS_API_KEY`) are attached as
  `Authorization: Bearer <key>` only to allowlisted game API requests, never
  logged, and redacted in any debug output.
- **Embedded meta:** `crates/bs-worker` embeds `content/meta.toml` with
  `include_str!("../../../content/meta.toml")` and parses it once per isolate
  via `std::sync::OnceLock<Result<MetaCatalog, DataError>>` (or
  `worker::once_cell`-free std `OnceLock`), normalizing brawler/map names via
  `parse_meta_catalog` (the extracted pure helper). Parse failure fails closed
  (500) rather than panicking; validate at build time via tests in `bs-core`/
  `bs-data` as today.
- **State:** no `DiskCache`. Short-lived per-isolate in-memory caches are
  allowed (mirroring `bs-api`'s `MemoryCache`/`IconCache` TTLs), but edge cache
  is handled by Workers Cache (`[cache] enabled = true`; no KV/D1 needed).

### 3.2 Route parity table

Workers Static Assets serve the built frontend assets (`web/`) with an
`assets/_headers` file; all `/api/v1/*` routes and `/favicon.ico` are handled
by the Worker.

| `bs-api` route | Method | Params | Response | Cache TTL | Worker target |
|---|---|---|---|---|---|
| `/` | GET | — | `text/html; charset=utf-8` (`web/index.html`) | none | Static Assets |
| `/styles.css` | GET | — | `text/css; charset=utf-8` | none | Static Assets |
| `/app.js` | GET | — | `application/javascript; charset=utf-8` | none | Static Assets |
| `/favicon.svg` | GET | — | `image/svg+xml; charset=utf-8`, `Cache-Control: public, max-age=86400` | 86400 | Static Assets |
| `/favicon.ico` | GET | — | `204 No Content` | none | Worker (or Static Assets placeholder); if Worker, attach security headers |
| `/api/v1/health` | GET | — | JSON (`status`, `service`, `meta_brawler_count`, `meta_map_count`, `player_cache_ttl_secs`, `events_cache_ttl_secs`, `disclaimer`) | `no-store` | Worker |
| `/api/v1/brawlers/metadata` | GET | — | JSON `{brawlers, count, source}` | `public, max-age=86400` | Worker + Workers Cache |
| `/api/v1/brawlers/{id}/icon` | GET | path `id: u64` (reject non-numeric: 400 `bad_request`; `id == 0`: 404) | `image/png` / `image/webp` / `image/jpeg` by magic bytes, `Cache-Control: public, max-age=86400`, `X-Content-Type-Options: nosniff` | hit 86400; miss 3600 (in-memory; Workers Cache does not negative-cache 404 by default) | Worker + Workers Cache |
| `/api/v1/events/active` | GET | — | JSON (`events`, `cached_at_epoch_secs`, `disclaimer`) | `public, max-age=300` | Worker + Workers Cache (edge) |
| `/api/v1/players/{tag}/plan` | GET | query: `coins`, `pp`, `coin_weight`, `pp_weight`, `include_buffies`, `include_unrated`, `top` (0..=250) | JSON plan response | `public, max-age=180` | Worker + Workers Cache |
| `/api/v1/players/{tag}/maps` | GET | query: `mode`, `top` (1..=10), `active_only` | JSON maps response | `public, max-age=180` | Worker + Workers Cache |

Notes:

- `bs-api` rate limiting (tower_governor, `30` requests per `300 ms` burst per
  peer IP) only applies to `events/active`, `players/{tag}/plan`,
  `players/{tag}/maps`, and is an in-memory per-node limiter. It cannot be
  ported directly to stateless Workers isolates; see Security & rate limiting
  notes below.
- Response JSON shapes, error JSON (`{"error": ..., "code": ...}`), status
  codes (`400 invalid_tag`, `400 bad_request`, `404 player_not_found`,
  `404 not_found`, `429 rate_limited` with `Retry-After`, `502
  upstream_auth_failed` / `upstream_unavailable`, `500 internal_error`), and
  the `DISCLAIMER` string must match `bs-api`.
- `bs-api` static responses use `include_str!`; in the Worker, `web/` assets
  are deployed as Workers Static Assets (or embedded if parity requires exact
  semantics).
- CORS: `bs-api` supports `BS_ALLOWED_ORIGINS` list (non-wildcard, GET/HEAD,
  `Content-Type` header). Worker can mirror via `[vars]` + response headers, or
  keep same-origin only (default empty origins means no CORS layer).

### 3.3 Security headers (`_headers` vs Worker)

- Workers Static Assets `_headers` file **only covers Static Assets responses**
  (`/`, `/styles.css`, `/app.js`, `/favicon.svg`, and any other static file).
  It must carry the exact strict CSP unchanged:
  `default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'`
  plus `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and
  `Referrer-Policy: no-referrer`.
- **`bs-worker` must explicitly attach the exact CSP,
  `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and
  `Referrer-Policy: no-referrer` headers on every Worker-served route**
  (`/api/v1/*`, `/favicon.ico`, and any JSON/icon/error responses), because
  `_headers` does not apply to Worker-generated responses.
- Keep the strict CSP string untouched (no `unsafe-inline`, no remote script/
  style origins).

### 3.4 Rate limiting note

`tower_governor`'s in-memory per-IP limiter (`30` requests per `300 ms` burst)
does **not** share state across stateless Workers isolates; porting it as an
in-isolate counter would be weaker and inconsistent. Instead:

- Workers Cache (`[cache] enabled = true` in Wrangler config) absorbs repeat
  hits at the edge (player 180 s, events 300 s, icons/metadata 86400 s), which
  is the primary protection for upstream quota and CPU.
- If the site is exposed publicly later, add optional Cloudflare edge rate
  limiting (WAF rate-limit rules / per-route rules) rather than an in-isolate
  limiter. No KV or D1 is required for the Free baseline.

### 3.5 Subrequest & CPU budget check (Workers Free limits)

Free-plan limits considered: **10 ms CPU per invocation**, **50 subrequests per
request (including redirects)**, **6 simultaneous outbound connections**, **128 MB
isolate memory**.

| Route | Cache-hit subrequests | Cache-miss subrequests (worst-case with redirects) | Simultaneous outbound | CPU risk / notes |
|---|---|---|---|---|
| Static Assets (`/`, `/styles.css`, `/app.js`, `/favicon.svg`) | 0 | 0 | 0 | None |
| `/favicon.ico` | 0 | 0 | 0 | None (204) |
| `/api/v1/health` | 0 | 0 | 0 | Meta already in `OnceLock`; tiny JSON |
| `/api/v1/events/active` | 0 | 1 + up to 5 redirect hops = 6 | 1 | JSON parse + dedupe/group; small payload; low |
| `/api/v1/players/{tag}/plan` | 0 | 1 + up to 5 redirect hops = 6 | 1 | **CPU risk:** player JSON parse + `rank_upgrades` over full meta catalog must fit 10 ms CPU; benchmark with worst-case 50+ brawlers/meta maps; if needed rely on Workers Cache for repeats |
| `/api/v1/players/{tag}/maps` | 0 | `active_only=false`: 1 + 5 = 6; `active_only=true`: 2 fetches + up to 10 hops = 12 | 1 (sequential) | **CPU risk:** similar to plan (`recommend_by_map_mode`); benchmark |
| `/api/v1/brawlers/metadata` | 0 | 1 + up to 5 hops = 6 | 1 | Light JSON parse + BTreeMap build |
| `/api/v1/brawlers/{id}/icon` | 0 | URL-map fetch (1 + 5 hops = 6) + CDN fetch (1 + 5 hops = 6) = **12** | 1 (sequential fetches; 2 if URL map and CDN fetch were overlapped) | **Explicit callout:** icon proxy is the most subrequest-heavy route; 12 worst-case subrequests are within the 50 limit, memory bounded by 512 KiB icon cap, CPU is header/byte scanning + copy. Add per-isolate URL-map TTL cache (86400 s) so most icon requests skip the BrawlAPI call (down to <= 6 subrequests), and Workers Cache absorbs repeats. |

All routes are far below 50 subrequests and 6 simultaneous connections;
isolate memory is dominated by the embedded meta catalog (small TOML) and
bounded icon copies. The main Free-plan risk is **10 ms CPU** on
`plan`/`maps` (and large player payload JSON parsing); measure with real
payloads during the spike and rely on Workers Cache, and consider raising to
Paid only if CPU exceeds the limit.

### 3.6 Secrets & configuration

- `BS_API_KEY`: set with `wrangler secret put BS_API_KEY` (encrypted secret).
  Never put it in `[vars]`, `wrangler.toml`, repo files, or logs. `bs-cli`'s
  redacted `Debug` behavior and the no-secret-in-errors rule must carry over.
- `BS_API_BASE_URL`: non-secret `[vars]` entry defaulting to
  `https://bsproxy.royaleapi.dev/v1` (the `bs-cli` default), validated at
  request/startup time with the pure allowlist validator; must remain in
  `BRAWL_HOST_ALLOWLIST` unless the allowlist is intentionally expanded.
- Optional mirror of `BS_ALLOWED_ORIGINS` only if cross-origin access is
  needed; default same-origin.
- Wrangler config essentials: `[cache] enabled = true` (Workers Cache),
  `assets = { directory = "...", binding = "ASSETS" }` or Workers Static
  Assets config with `_headers` in the assets directory, compatibility date
  compatible with `worker` crate and Wrangler `4.69.0+`.

### 3.7 Upstream egress verification checklist (Worker spike)

Before relying on the design, run a remote Worker spike (e.g. a temporary
route or `wrangler dev --remote`) and confirm:

- [ ] `GET https://bsproxy.royaleapi.dev/v1/events/rotation` with
      `Authorization: Bearer $BS_API_KEY` returns `200` JSON with no Cloudflare
      challenge (`403`/`1010`/`1020` HTML/WAF block) from Worker egress.
- [ ] Worker egress can reach `https://api.brawlapi.com/v1/brawlers` and
      `https://api.brawlapi.com/v1/maps` without `403`/`1010`/WAF blocks.
- [ ] Worker egress can reach `https://cdn.brawlify.com` icon URLs returned by
      BrawlAPI (`imageUrl2`/`imageUrl`), returns `200` image bytes, and any
      redirects stay within `cdn.brawlify.com` (validated by
      `validate_icon_redirect_url`).
- [ ] Confirm game API IP-whitelist expectations: the default proxy requires
      whitelisting `45.79.218.79` (bsproxy) in the Supercell developer portal,
      not the Worker egress IP. Calling `api.brawlstars.com` directly from a
      Worker would require the Worker egress IP to be whitelisted, which is not
      stable on Workers Free; keep the proxy default.
- [ ] Verify redirect behavior with `worker::Fetch` manual hop loop (max 5),
      `Retry-After` parsing, and 403 `reason` handling (`accessDenied` vs
      `accessDenied.invalidIp`) produce sanitized errors with no secret/body
      leakage.
- [ ] Verify `wrangler secret list` shows only secret names, and logs contain
      no `BS_API_KEY` value.

### 3.8 Release profile and build notes for `bs-worker`

In `crates/bs-worker/Cargo.toml` / workspace profile as appropriate:

```toml
[profile.release]
lto = true
codegen-units = 1
# Do NOT set `strip = true`: stripping can drop custom Wasm sections that
# worker-build/wrangler need (e.g. exported metadata/section data).
```

Worker build optimization: `wasm-opt = ["-O"]` (worker-build package metadata,
e.g. `[package.metadata.worker] wasm-opt = ["-O"]`) to keep the Wasm binary
small without aggressive size passes that could break debug/section info.
Build command: `worker-build --release` via Wrangler `[build] command`.

`bs-worker` must not add `reqwest`/`tokio`/`std::fs`; rely on `worker` crate's
`Fetch`, `Headers`, `Response`, `Cache` (Workers Cache), and `js_sys` clock for
timestamps (e.g. epoch seconds) instead of `SystemTime`.

### 3.9 Toolchain note (WSL2)

Use a **native Linux Node.js LTS** inside WSL2 (e.g. via `nvm`, `fnm`, or
NodeSource apt packages) to run Wrangler `4.69.0+`. Avoid invoking Windows
Node/npm through interop (`/mnt/c/Program Files/nodejs/npm`): verify
`command -v node` and `command -v npm` resolve under the Linux home
(`/home/...`), and keep Wrangler auth (`wrangler login`/`CLOUDFLARE_API_TOKEN`)
in the WSL2 environment. Confirm `npx wrangler --version` reports `4.69.0` or
newer before running the spike.
