# imgproxy S3 Cache Proxy

A standalone Rust reverse proxy that caches imgproxy responses in S3-compatible
object storage. Cache hits stream from storage. Cache misses stream from imgproxy
to the client while collecting a RAM-only copy, then upload the complete response
in the background.

The project name, Cargo package, executable and example Docker image are
`imgproxy-s3-cache-proxy`. Image transformation remains the responsibility of a
separate imgproxy service.

## What it provides

- Persistent S3-compatible response caching with path-style storage requests.
- Format-aware keys based on the processing path and raw `Accept` header.
- Streaming delivery, cache-outage fallback and complete-body cache writes.
- RAM-only miss buffering, with no configured image-size or concurrency cutoff.
- Native OpenTelemetry metrics, traces and correlated logs; export is opt-in.
- A standalone locked Cargo build and an unprivileged Docker runtime.

## Start locally

You need an imgproxy endpoint, an existing S3-compatible bucket, and credentials
with object read/write access. Install Rust through rustup; the repository pins
its toolchain in [rust-toolchain.toml](rust-toolchain.toml).

Copy [.env.example](.env.example) to `.env`, fill in your endpoints and credentials,
and use addresses reachable from the process. Do not commit `.env`.

```sh
cargo build --release --locked
cargo run --release --locked
```

The default listener is `0.0.0.0:3000`. Check process liveness:

```sh
curl --fail http://127.0.0.1:3000/healthz
```

A successful health response does not verify imgproxy or storage connectivity.
Use a real image request to verify the complete path; see [the HTTP guide](docs/HTTP-AND-CACHING.md).

## Run with Docker

```sh
docker build -t imgproxy-s3-cache-proxy:local .
docker run --rm --read-only --env-file .env \
  -p 127.0.0.1:3000:3000 imgproxy-s3-cache-proxy:local
```

Use container-reachable endpoints in `.env`. Connect to the same Docker network
as your upstream/storage containers, or use Docker Desktop's `host.docker.internal`
for host services. The image runs as UID/GID `65532:65532`; no writable cache mount
is required. See [operations](docs/OPERATIONS.md) for networking, shutdown and upgrades.

## Documentation

| Guide | Contents |
| --- | --- |
| [Architecture](docs/ARCHITECTURE.md) | Request flow, module ownership, memory and lifecycle |
| [Configuration](docs/CONFIGURATION.md) | Required settings, defaults, `.env`, storage and telemetry identity |
| [HTTP and caching](docs/HTTP-AND-CACHING.md) | Routes, cache keys, headers, invalidation and failure behavior |
| [Observability](docs/OBSERVABILITY.md) | Instruments, OTLP, log correlation, propagation and shutdown |
| [Operations](docs/OPERATIONS.md) | Docker, storage permissions, capacity, troubleshooting and upgrades |
| [Development](CONTRIBUTING.md) | Source layout, local checks, test layers and change conventions |
| [Verification and benchmarks](bench/README.md) | Reproducible checks, fixtures and benchmark methodology |
| [Fix history](docs/FIXES.md) | Extraction defects, individual commits and compatibility notes |
| [Changelog](CHANGELOG.md) | Changes since extraction |

## Behavior to plan around

Misses and pending uploads retain whole response bodies in RAM. There is no disk
spool, image-size ceiling, miss coalescing or application eviction policy. Available
process memory and provider limits still apply. Successful responses use a one-year
immutable cache policy, so source URLs must be versioned or deliberately invalidated.

The public image route is `/unsafe/...`. This service does not authenticate callers,
verify imgproxy URL signatures, or implement rate limiting. Configure access and
source restrictions at the upstream or edge appropriate to your deployment.

## Verification status

The renamed implementation passed Windows unit/OTLP tests, native/container image
regressions and a real imgproxy/Garage flow. See [rename verification](bench/RENAME-VALIDATION.md)
for its source and image identity. Earlier [OTel verification](bench/OTEL-VALIDATION.md)
also covers Linux SIGTERM flushing. Historical reports retain the names and image
IDs actually tested; the Node/Rust [performance measurements](bench/RESULTS.md)
predate OTel instrumentation.

## License and provenance

Licensed under AGPL-3.0-only; see [LICENSE](LICENSE), with extraction attribution in
[NOTICE.md](NOTICE.md). Historical source paths and measurement identities are
retained intentionally.
