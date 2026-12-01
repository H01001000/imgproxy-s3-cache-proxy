# Verification and benchmarks

Tools for imgproxy S3 Cache Proxy. See [development](../CONTRIBUTING.md) for the
full test matrix and [the project overview](../README.md) for runtime setup.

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

Native fixture/benchmark launches set OTEL_SDK_DISABLED=true so an inherited
Collector setting or a local .env cannot ship test telemetry. The dedicated Cargo
OTLP integration tests explicitly exercise exporters in isolated subprocesses.

The fixtures use generated dummy bytes and local dummy credentials. They neither
contact a real imgproxy/storage endpoint nor measure actual encoding performance.

## Docker end-to-end checks

Build the Dockerfile, then set PROXY_TEST_DOCKER_IMAGE to the built image tag.
Run `node bench/check.mjs` for the eight existing regression cases inside the
container, and `node bench/real-e2e.mjs` for an actual imgproxy + Garage S3 flow.
No external Node monorepo or npm dependencies are required for these checks.

The real flow uses a generated 128x64 PNG, verifies a 32x16 PNG transformation,
negotiates PNG/WebP variants at the same URL, waits for authenticated Garage cache
writes, then stops imgproxy and compares all three cached responses byte for byte.
The proxy runs as UID/GID 65532 with a read-only root filesystem and no mounts.
Only the proxy port is published, bound to localhost. Garage's test data is tmpfs.
Containers/networks and the temporary RPC config are removed afterward. Images and
build cache remain local. Results and exact image identities are saved in
docker-e2e-results.json; detailed test logs remain ignored in bench/work.


## Report snapshots

- [RESULTS.md](RESULTS.md) and results.json: pre-OTel Node/Rust performance comparison.
- [DOCKER-E2E.md](DOCKER-E2E.md) and docker-e2e-results.json: initial real-container verification.
- [OTEL-VALIDATION.md](OTEL-VALIDATION.md) and otel-docker-e2e-results.json: OTel implementation verification.
- [RENAME-VALIDATION.md](RENAME-VALIDATION.md) and rename-docker-e2e-results.json: renamed executable/container verification.

Reports preserve their measured revisions, old package/image names and exact
identities. They are not automatically updated by a rename. Set DOCKER_E2E_REPORT
to a distinct filename when retaining an earlier runtime evidence snapshot.
