# OpenTelemetry validation

Implementation commit: `c7634a888b9669f49a674f0302378b1def72db54`.
Runtime image: `imgproxy-proxy:otel-c7634a8` (`sha256:f6e6c0897c3708920c71653c8a783a4c0c0d20635d3161d789e3e2c4ab16beb4`), 155278034 bytes.

## Completed checks

- Formatting and strict Clippy passed.
- Windows release tests: six unit/configuration tests and four subprocess integration tests passed.
- Linux release tests: six unit/configuration tests and five subprocess integration tests passed.
- Real HTTP/protobuf and gRPC receivers decoded all three OTLP signals.
- Assertions checked common resource overrides, structured stdout and OTLP log trace/span correlation, incoming/outgoing traceparent and baggage, cache hit/miss counters, bounded dimensions, full-body response duration, delayed upload separation, body failures and client cancellations.
- Disabled/no-endpoint/signal-specific settings and unavailable Collectors preserved service behavior.
- Linux SIGTERM test used 60-second export delays, stopped with a cache upload pending, then verified the upload completed and all three signals flushed on shutdown.
- Native image regressions: eight passed.
- Docker runtime build passed. Container image regressions: eight passed.
- Real imgproxy + authenticated Garage flow passed: 128x64 to 32x16 PNG, PNG/WebP variants, and byte-for-byte cached responses with imgproxy stopped.
- Runtime container used UID/GID 65532, read-only root filesystem and no mounts.

## Scope and remaining validation

- Default stdout logging is JSON; OTLP shipping remains opt-in. No monitoring backend, live Collector configuration, registry publication or production service was changed.
- The source remains standalone/generic. Optional operator node attributes can be supplied through OTEL_RESOURCE_ATTRIBUTES.
- Test containers and networks were cleaned up. Local Docker images and build cache remain available.
- TLS support is configured, but certificate-authenticated OTLP endpoints were not exercised. ARM64 and remote CI were not run.
- The existing performance benchmark predates this instrumentation; no new performance claim is made.

See [OBSERVABILITY.md](../docs/OBSERVABILITY.md) for configuration/instrument names and [otel-docker-e2e-results.json](otel-docker-e2e-results.json) for runtime-image evidence.
