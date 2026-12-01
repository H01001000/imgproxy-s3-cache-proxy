# Changelog

Changes since extraction. Historical entries retain the names used at the time.

## Standalone packaging
- Replace inherited Cargo edition with explicit package metadata and pin Rust 1.95.0.
- Build with the committed lockfile; Docker includes the manifest, lockfile and source.
- Use a glibc runtime with CA certificates/OpenSSL and an unprivileged user.
- Initial validation lacked a running Docker daemon. Docker Desktop was subsequently launched; the image build and container E2E passed.

## Configured generic upstream
- Use the validated IMGPROXY_URL instead of a hard-coded public domain.
- Join paths without an extra slash, preserving encoded source URLs and optional base prefixes.
- Replace the storage provider's project-specific label with static-env.
- Add URL validation and path-preservation regression tests.

## Cache read outage fallback
- Treat S3 errors other than NoSuchKey as a logged cache bypass.
- Continue to imgproxy so optional storage cannot make otherwise healthy images fail.

## HTTP cache metadata parity
- Set Vary: Accept and one-year immutable Cache-Control on hits and successful fresh images.
- Keep the existing path + raw Accept key format for storage compatibility.

## Isolate cache writer failures
- Stop feeding a failed S3 upload without stopping the response producer.
- A failed optional cache branch no longer truncates the image delivered to the client.

## Incomplete-body integrity and unrestricted RAM-only caching
- Replace the live S3 upload channel with a RAM-only BytesMut cache copy.
- Propagate upstream read errors and reject a mismatched Content-Length.
- Upload only after successful end-of-stream; aborted requests drop incomplete bytes.
- Freeze the completed buffer without copying, then use a known-length retryable S3 body.
- No disk spool, object-size cutoff, or configured concurrency limit, as requested.
- RAM use grows with concurrent misses and pending uploads; process OOM remains possible.

## Defensive metadata handling and Rust cleanup
- Let the HTTP response builder report invalid cached Content-Type instead of panicking.
- Remove redundant conversions/clones and simplify typed error destructuring.

## Dependency cleanup
- Use the S3 SDK's Region type directly; remove unused AWS config/SSO/STS dependencies.
- Remove unused channel/body dependencies and unused reqwest JSON/form/multipart features.
- Declare tokio-util's io feature explicitly for streaming cache hits.

## Native OpenTelemetry
- Add native OTel metrics, traces and correlated stdout/OTLP logs using the Fabric signal contract.
- Keep export opt-in; support HTTP/protobuf, gRPC, per-signal overrides and SDK disablement.
- Use one generic service resource and standard OTEL_* identity overrides.
- Instrument cache results, upstream/body lifetimes, uploads, request duration, active work and bytes.
- Propagate W3C trace context/baggage to imgproxy; keep metric dimensions bounded.
- Preserve RAM-only unrestricted caching; join/cancel uploads before bounded provider flushing.
- Add typed HTTP/gRPC receiver tests, streaming/cancellation checks and Unix SIGTERM coverage.

## Project rename and documentation
- Rename the package, executable, Docker command and default telemetry identity to imgproxy-s3-cache-proxy.
- Document architecture, configuration, HTTP/cache behavior, operations, troubleshooting, development and verification.
- Preserve metric names, cache keys, source attribution and historical measurement identities.

## Orchestrator health-probe compatibility
- Include curl in the unprivileged runtime image so Coolify HTTP health checks can run inside the container.
- Verify the in-container curl probe in the real imgproxy/Garage E2E flow.
