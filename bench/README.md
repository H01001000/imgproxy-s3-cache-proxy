# Node versus Rust benchmark

## Scope

Compare the unmodified Node/Express proxy from a supplied monorepo checkout with
the fixed standalone Rust/Axum release binary. This compares these implementations,
not the languages in isolation. Neither proxy performs image transformations.

- Localhost HTTP upstream and S3-compatible HTTP fixture in a separate Node process.
- S3 fixture exercises SDK requests and bodies; it does not verify signatures or
  reproduce Garage, AWS, TLS, network latency, multipart uploads or failure retries.
- Sizes: 32 KiB, 256 KiB, 2 MiB; cache hits and unique-URL misses.
- 16 concurrent keepalive clients, 0.5-second warmup, then wait for every warmup miss upload to finish before timing; 3-second measured runs.
- Three repetitions, alternating implementation order between repetitions.
- Fixture discards measured miss uploads after draining their request bodies,
  avoiding unbounded fixture storage. Warmed cache objects remain available.
- Node sources are compiled with existing @swc/core and used without edits.
- Both proxies log to files. Rust uses one Tokio worker; Node uses its normal
  single event loop. There are no CPU affinity/resource limits.
- Status and response byte length are validated for every timed request. Separate
  integration tests validate image bytes, variants and failure behavior.
- Windows peak process RSS includes startup/warmup; CPU delta surrounds the timed run and pending-upload drain.
- All components share the host. Fixture/load generation can limit throughput.
- Cache-miss latency ends when client delivery completes; Rust caches asynchronously
  afterward. S3 GET/PUT/upstream counts are included to expose the actual work.

## Reproduce

```sh
cargo build --release --locked
node bench/check.mjs
node bench/run.mjs /absolute/path/to/node-monorepo
```

The Node source checkout must have installed dependencies. BENCH_SECONDS,
BENCH_REPETITIONS and BENCH_CONCURRENCY override defaults. RUST_PROXY_BIN overrides
the native executable. Raw records and source hashes are in results.json.

The fixtures use generated dummy bytes and local dummy credentials. They neither
contact a real imgproxy/storage endpoint nor measure actual encoding performance.
