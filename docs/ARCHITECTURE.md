# Architecture

[Project overview](../README.md) · [HTTP/cache contract](HTTP-AND-CACHING.md)

## Service boundary

Clients send imgproxy processing paths to this service. It handles response
caching and delivery; a separate imgproxy instance downloads source images and
performs transformations. S3-compatible storage holds processed responses. The
service creates neither buckets nor an imgproxy instance.

```mermaid
flowchart LR
    C[Client / CDN] --> P[imgproxy S3 Cache Proxy]
    P -->|GetObject| S[S3-compatible cache]
    P -->|cache miss / read failure| I[imgproxy]
    I --> O[Source image origin]
    P -->|complete response only| U[Background PutObject]
    U --> S
    P -->|optional OTLP| T[Collector]
```

## Request flow

1. Axum selects the route. Middleware extracts W3C trace context/baggage and starts
   a server span plus active-request instrumentation.
2. The image handler hashes the original URI path followed by the raw `Accept`
   header, then issues an S3 `GetObject`.
3. A hit streams the stored body directly to the client, preserving its content
   type and applying the common HTTP cache headers.
4. A missing object or storage read error falls back to imgproxy. The handler
   appends the full image request path to `IMGPROXY_URL` and forwards `Accept`
   plus outgoing W3C context headers.
5. A miss body streams to the client while a `BytesMut` accumulates a cache copy.
   An upstream read error or length mismatch prevents any upload. Dropping an
   incomplete response body drops its cache copy too.
6. After successful EOF, the buffer is frozen into `Bytes` without a complete-body
   copy. A tracked background task sends a known-length `PutObject` body.
7. Request instrumentation completes with the HTTP body, independently of the
   later cache upload. Upload spans retain the originating trace relationship.

A complete transport body is the integrity boundary. The proxy does not decode
images or verify that an upstream `image/*` response actually contains a valid image.

## Module map

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Process bootstrap, listener, signals, HTTP drain, upload join, provider flush |
| `src/config.rs` | Required application/storage environment, upstream validation and path construction |
| `src/app.rs` | Router and middleware assembly |
| `src/state.rs` | Explicit shared configuration, metric handles and upload lifecycle resources |
| `src/routes/health.rs` | Process liveness |
| `src/routes/proxy.rs` | Cache lookup, upstream request, response metadata and stream assembly |
| `src/routes/request_context.rs` | Incoming propagation and response-lifetime instrumentation |
| `src/cache.rs` | Complete-body RAM buffering and tracked background uploads |
| `src/error.rs` | Typed handler errors mapped to HTTP responses |
| `src/observability.rs` | Providers, resource identity, subscriber installation, OTLP export and flush |
| `src/observability/config.rs` | Signal enablement and protocol validation |
| `src/observability/logging.rs` | Structured stdout formatting and correlated OTel log bridge |
| `src/observability/metrics.rs` | Instruments, operation guards and response-body tracking |
| `tests/telemetry.rs` | Typed OTLP receivers and real subprocess integration tests |
| `bench/` | Image fixtures, Docker E2E tools, Node baseline comparison and historical evidence |

## Memory and concurrency

Hits use streaming storage bodies. Misses buffer the full response and may retain
that buffer through upload retries. `freeze()` transfers the completed allocation;
it does not eliminate the memory required for the image or allocation growth while
collecting it. Capacity depends on concurrent misses, object sizes, upload speed
and pending tasks. There is no configured size/concurrency cap or disk fallback.

There is also no shared miss lock: simultaneous requests for an uncached key may
fetch, buffer and upload it independently. The Tokio task tracker owns completion
tracking, not a job queue or admission-control policy. No persistent queue retries
an upload after the process exits.

## Lifecycle and failure boundaries

Bootstrap constructs telemetry before application state, so instrument handles use
the installed providers. Resources are passed explicitly through `AppState`.
The upstream HTTP client is shared. Each upload keeps its storage client/buffer
alive until it completes or is cancelled.

SIGINT/SIGTERM stops accepting HTTP work and drains active HTTP requests. The
tracker is then closed and pending uploads are given five seconds to finish.
Remaining uploads are cancelled and joined. Finally, providers flush with a fresh
five-second total budget outside the application cancellation path.

HTTP drain has no application-wide deadline; the upstream imgproxy request itself
has a ten-second total timeout. Storage uses SDK timeout/retry behavior rather
than that upstream deadline. Operators should allow shutdown time appropriate to
active requests, upload drain and telemetry flush.

S3 read failures are recoverable cache bypasses. Upload failures are recoverable
cache-fill failures. Upstream/request body failures fail that delivery and do not
publish incomplete cache data. Collector outages affect telemetry, not image
availability. See [operations](OPERATIONS.md) for diagnosis.
