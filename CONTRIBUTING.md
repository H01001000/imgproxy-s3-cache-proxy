# Development

[Project overview](README.md) · [Architecture](docs/ARCHITECTURE.md)

## Tools and first build

Use rustup with the checked-in [toolchain](rust-toolchain.toml): Rust 1.95.0,
rustfmt and Clippy. Cargo owns the service dependencies; no Node/Yarn workspace
or original monorepo is required to compile it. Commit Cargo.lock for reproducible
application builds. Native linking prerequisites depend on the target platform;
the Docker builder supplies the Linux build environment.

```sh
cargo build --release --locked
cargo run --release --locked
```

Configure local endpoints and credentials through the environment or a local
`.env`. Neither `.env` nor files under `bench/work` belong in commits.
Node 24 is needed for the JavaScript regression/benchmark harness; Docker is needed
for container checks. The Rust telemetry tests run without Docker.

## Routine checks

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --release --locked
cargo build --release --locked
node bench/check.mjs
```

The executable is `target/release/imgproxy-s3-cache-proxy` on Unix and
`target/release/imgproxy-s3-cache-proxy.exe` on Windows. CARGO_BIN_EXE references,
Docker entrypoints and harness defaults must match the package name.

## Test layers

| Layer | Command / location | What it verifies |
| --- | --- | --- |
| Unit/configuration | `cargo test --release --locked`; inline source tests | URL construction, cache-key compatibility, response headers and telemetry configuration |
| Typed OTLP integration | `tests/telemetry.rs`, included by Cargo tests | Real subprocess HTTP/gRPC export, resources, propagation, correlation, full-body timing, cancellation and opt-in/failure behavior |
| Unix shutdown | Cargo tests on Unix | Upload joining and final signal flush after SIGTERM |
| Native image regressions | `node bench/check.mjs` | Bytes, cache variants, storage failures, incomplete bodies, 16 MiB fills and client cancellation |
| Container image regressions | Same command with PROXY_TEST_DOCKER_IMAGE | The same image behavior using the built runtime container |
| Real image/storage flow | `node bench/real-e2e.mjs` | Actual imgproxy resize/format negotiation and authenticated Garage cache reads with imgproxy stopped |
| Performance comparison | `node bench/run.mjs <node-source-repo>` | Repeated synthetic Node-versus-Rust cache-hit/miss measurements |

The Cargo tests use temporary local receivers and dummy storage credentials.
The real image test uses disposable Docker containers, a generated PNG and an
isolated Garage bucket/key. Neither is a production deployment test. See
[bench/README.md](bench/README.md) for prerequisites and fixture limitations.

## Docker verification

```sh
docker build -t imgproxy-s3-cache-proxy:test .
```

POSIX shell:

```sh
export PROXY_TEST_DOCKER_IMAGE=imgproxy-s3-cache-proxy:test
node bench/check.mjs
node bench/real-e2e.mjs
```

PowerShell:

```powershell
$env:PROXY_TEST_DOCKER_IMAGE = 'imgproxy-s3-cache-proxy:test'
node bench/check.mjs
node bench/real-e2e.mjs
Remove-Item Env:PROXY_TEST_DOCKER_IMAGE
```

The helper downloads its test images as needed and removes its containers/networks
on completion. Docker images and build cache remain local. Set DOCKER_E2E_REPORT
to a separate report filename when preserving a prior evidence snapshot. Tests
must never point at production storage, sources or Collector credentials.

CI defines Windows/Linux native checks and an Ubuntu Docker build plus both
container flows in [.github/workflows/ci.yml](.github/workflows/ci.yml). A local
pass is not evidence that a remote workflow has run.

## Benchmarks

The Node baseline helper reads `apps/imgproxy-proxy/src` from a supplied original
monorepo with dependencies already installed, then compiles that source with its
existing SWC. This input path intentionally keeps the old name. It is unrelated
to the standalone Rust crate's renamed directory.

Recorded performance results identify their actual source revisions and toolchain.
They predate OTel instrumentation. Any new claim needs fresh measurements of the
intended version. Preserve raw data and the conditions under which it was measured.

## Change boundaries

Keep cache semantics, transport policy, telemetry configuration and measurement
changes focused and reviewable. Preserve unrelated edits and never commit secrets.
A change to key construction, Accept handling, content metadata or immutable cache
policy can affect existing objects and downstream clients; document compatibility.

Maintain streaming backpressure, complete-body-only writes and the explicit
RAM-only/no-size-cutoff behavior. Native OTel APIs own signal instrumentation;
bootstrap owns providers and shutdown. Never hold a thread-local span/context guard
across an async await. Keep labels bounded and exporter diagnostics out of the log
export loop. Add tests for externally visible behavior or meaningful failure paths.

Update the relevant guide when behavior changes. Keep historical reports and
source attribution accurate instead of renaming old measured artifacts retroactively.
