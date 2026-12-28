# bs-worker

Cloudflare Workers Free (Wasm) port of the `bs-api` routes, reusing `bs-core`
and the portable (`default-features = false`) surface of `bs-data`.

## Build and deploy

Run from `crates/bs-worker`:

```bash
worker-build --release          # Rust -> Wasm bundle in ./build
wrangler secret put BS_API_KEY # encrypted secret; never put this in [vars]
wrangler deploy                 # deploys from crates/bs-worker/wrangler.toml
```

`BS_API_BASE_URL` defaults to `https://bsproxy.royaleapi.dev/v1` and is
validated against the `bs-data` host allowlist. Workers Static Assets serve
`public/` (including `public/_headers` with the strict CSP); all
`/api/v1/*` routes and `/favicon.ico` are handled by the Worker, which attaches
the same security headers to every response.
