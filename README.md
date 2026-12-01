# imgproxy-proxy

A standalone Rust/Axum streaming HTTP cache in front of imgproxy, backed by
S3-compatible object storage. It does not transform images itself.

## Build and run

```sh
cargo build --release --locked
# Configure the variables documented in .env.example, or provide a local .env.
cargo run --release --locked
```

The pinned toolchain is declared in rust-toolchain.toml. No Node, Yarn, original
monorepo configuration, or workspace parent is needed to build the service.

```sh
docker build -t imgproxy-proxy .
docker run --rm --env-file .env -p 3000:3000 imgproxy-proxy
```

The container runs as UID/GID 65532. The proxy does not spool image data to disk.

## Configuration

| Variable | Meaning |
| --- | --- |
| LISTEN_ADDRESS | Bind socket, defaults to 0.0.0.0:3000 |
| IMGPROXY_URL | Required HTTP(S) base URL; optional path prefix; no credentials/query/fragment |
| S3_DEFAULT_REGION | Required S3 region |
| S3_ENDPOINT_URL | Required S3-compatible endpoint |
| S3_BUCKET_NAME | Required cache bucket |
| S3_ACCESS_KEY_ID | Required storage access key |
| S3_SECRET_ACCESS_KEY | Required storage secret key |
| RUST_LOG | tracing filter; defaults to info |

S3 uses path-style requests and computes request checksums only when required.
Cache credentials are for object reads/writes; the service does not create buckets.

## HTTP contract

- GET /healthz: process liveness (not a storage or upstream readiness probe).
- GET /unsafe/{path}: pass the imgproxy processing path to the configured upstream.
- Cache key: lowercase SHA-256 of the request path followed by the raw Accept header,
  matching the original Node implementation. Query strings are not forwarded or
  included in the key; encode source queries in the imgproxy path as usual.
- Forward Accept for format negotiation. Cached Content-Type is preserved.
- Upstream HTTP requests retain the original Rust implementation's 10-second total timeout.
- Successful images, both hits and misses: Vary: Accept and
  Cache-Control: public, max-age=31536000, immutable.
- This policy assumes immutable source URLs. Updating an image at the same URL
  requires changing/versioning its URL or invalidating storage and downstream caches.
- Cache read failures fall back to imgproxy. Upstream HTTP errors preserve status;
  transport/body errors fail the request or its already-started body.

## Streaming and cache integrity

The client receives chunks while a copy accumulates in RAM. There is no disk
spool, configured object-size cutoff, or configured concurrency cap. Upstream and
client backpressure govern delivery; S3 is not involved until the body is complete.
Only a successful complete response is uploaded. A read error, length mismatch or
client cancellation drops the incomplete cache copy. The completed BytesMut is
frozen without a full-image copy and becomes a known-length, retryable SDK body.
S3 upload failure cannot truncate the client response.

RAM use grows with the size and number of concurrent misses and pending uploads;
there is no application memory ceiling and the process can run out of memory.
Cache hits stream directly from S3 without buffering the full object. Concurrent
misses for the same key are not coalesced. There is no eviction policy or object
expiry in this proxy; configure bucket lifecycle externally if needed.

## Observability

Native OpenTelemetry metrics, traces, and correlated logs are available. Stdout
logging stays enabled; OTLP export is opt-in through a Collector endpoint.
See [the observability contract](docs/OBSERVABILITY.md) for instruments, identity,
configuration, propagation, and shutdown behavior.

## Verify and benchmark

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --release --locked
cargo build --release --locked
node bench/check.mjs
# Container-mode failure cases and real imgproxy + Garage S3 flow:
# Set PROXY_TEST_DOCKER_IMAGE to your built Docker image, then run:
# node bench/check.mjs
# node bench/real-e2e.mjs
node bench/run.mjs /path/to/node-monorepo
```

The bench scripts require Node and use only its standard library except that
baseline compilation loads the existing monorepo's @swc/core. The monorepo must
already have its dependencies installed. Sources are copied into ignored bench/work
and compiled without edits; no real .env, storage credentials or production services
are used. Set RUST_PROXY_BIN to override the native release executable path.
See bench/README.md for methodology/results and CHANGELOG.md for individual fixes.

## Provenance and license

See NOTICE.md and LICENSE. Runtime configuration and examples are generic. Original
project names remain only in source attribution, not runtime behavior.
