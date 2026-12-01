# Observability contract

This service follows the Fabric Go service's native-OTel design: common signal
semantics and OTLP, with language-native instrumentation. It does not import a
cross-language helper framework or depend on any particular backend.

## Signals and configuration

Structured logs always go to stdout. LOG_FORMAT is json by default, or text.
RUST_LOG controls log filtering (default info); span instrumentation is independent
of the console log level. Application tracing events are bridged to OTLP logs,
with native trace/span fields. Stdout includes trace_id/span_id inside an active
span. SDK/exporter diagnostics go to stdout only, preventing export recursion.

OTLP export is off unless OTEL_EXPORTER_OTLP_ENDPOINT or a signal-specific endpoint
is configured. OTEL_{TRACES,METRICS,LOGS}_EXPORTER accepts otlp or none. Setting otlp
alone does not enable shipping or fall back to localhost. OTEL_SDK_DISABLED=true
disables shipping and trace recording while preserving stdout. Invalid explicit
exporter/protocol/endpoint configuration fails startup; an unreachable Collector
does not stop image delivery.

HTTP/protobuf is the default; grpc is supported. The global OTLP endpoint is a
base URL (normally http://collector:4318 for HTTP, http://collector:4317 for gRPC).
For HTTP, SDK exporters append /v1/traces, /v1/metrics, /v1/logs. Signal-specific
OTEL_EXPORTER_OTLP_{TRACES,METRICS,LOGS}_ENDPOINT values override it and must include
the full HTTP signal path. Per-signal _PROTOCOL overrides OTEL_EXPORTER_OTLP_PROTOCOL.
SDK exporters handle standard headers, TLS/certificate settings, compression,
timeouts and retry behavior. HTTPS uses the same AWS-LC TLS provider as the existing
HTTP/storage stack. Export queues and retries are bounded; telemetry is not a
durable audit log.

Typical opt-in configuration:

```sh
OTEL_SERVICE_NAME=imgproxy-s3-cache-proxy
OTEL_RESOURCE_ATTRIBUTES=service.version=release-id,deployment.environment.name=production,node.id=my-node
OTEL_EXPORTER_OTLP_ENDPOINT=http://collector:4318
OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
```

Operators can route the Collector to metrics, trace and log backends. There is no
Prometheus /metrics endpoint: metrics are pushed through OTLP.

## Identity

All three providers use one resource: service.name (imgproxy-s3-cache-proxy), service.version
(SERVICE_VERSION or the Cargo package version), a fresh service.instance.id per
process, deployment.environment.name (development), and standard SDK metadata.
OTEL_RESOURCE_ATTRIBUTES overrides defaults; OTEL_SERVICE_NAME takes priority for
service.name. Optional node/region/zone attributes are supplied through standard
resource attributes, rather than Fabric-specific environment aliases or hard-coded
private topology. Do not put secrets in resource attributes.

## Traces and propagation

Stable span names are http.request (server), cache.lookup, upstream.fetch, and
cache.upload (clients). Incoming W3C Trace Context and Baggage are extracted;
upstream imgproxy requests carry the current child context. S3 SDK operations have
local client spans; this service does not inject custom trace headers into S3.
Request spans end at response completion, body error, or cancellation, rather than
when the handler returns headers. Upstream spans cover body consumption too.
Background upload spans retain the originating trace/parent without keeping the
HTTP request span open. No source URL, raw Accept value, cache key, or arbitrary
error message is used as a metric dimension. Request paths/source URLs are omitted
from application logs, and reqwest error URLs are stripped before logging.

OTEL_TRACES_SAMPLER and OTEL_TRACES_SAMPLER_ARG are read by the SDK. Sampling affects
traces, not metric counts. Diagnostics do not need synthetic trace IDs outside an
active operation.

## Metrics

| Instrument | Type/unit | Dimensions |
| --- | --- | --- |
| image.proxy.requests | Counter, {request} | http.request.method, http.route, http.response.status_code, result |
| image.proxy.request.duration | Histogram, s | same |
| image.proxy.requests.active | Up/down counter, {request} | http.request.method, http.route |
| image.proxy.response.bytes | Counter, By | http.request.method, http.route |
| image.cache.lookups | Counter, {operation} | result=hit/miss/error/cancelled |
| image.cache.lookups.duration | Histogram, s | result |
| image.cache.lookups.active | Up/down counter, {operation} | none |
| image.upstream.requests | Counter, {operation} | result=success/error/cancelled |
| image.upstream.requests.duration | Histogram, s | result |
| image.upstream.requests.active | Up/down counter, {operation} | none |
| image.cache.uploads | Counter, {operation} | result=success/error/cancelled |
| image.cache.uploads.duration | Histogram, s | result |
| image.cache.uploads.active | Up/down counter, {operation} | none |

Duration buckets are 1ms, 5ms, 10ms, 25ms, 50ms, 100ms, 250ms, 500ms, 1s, 2.5s, 5s,
10s (+Inf). Operation metrics attach active trace context for SDK exemplar support.
Routes are /healthz, /unsafe/{*wildcard}, or unmatched; methods are allowlisted or
OTHER. HTTP status codes are bounded numeric values. Body failures are errors;
aborted requests and operations are cancelled. Completed 4xx HTTP responses are
counted as delivered successfully, with their status retained; upstream rejection
still records an upstream operation error. Health requests are included by route.
Backend exporters may translate dotted instrument names and add counter suffixes.

## Shutdown and reliability

Bootstrap owns providers, resources, global registration and shutdown. Both SIGINT
and SIGTERM stop HTTP acceptance and drain active requests. Background cache uploads
are tracked and joined: after 5 seconds, any remaining uploads are cancelled and
joined. Providers then flush with a separate total 5-second budget outside the
cancelled application context. Telemetry operations do not synchronously export
on the HTTP request path. RAM-only unrestricted image caching is preserved.

## Validation

`cargo test --release --locked` includes real subprocess HTTP/protobuf and gRPC
collector receivers. Assertions cover all signals, resource overrides, log/trace
correlation, traceparent/baggage propagation, cache hit/miss counters, full-body
timing, delayed upload separation, cancelled/error streams, endpoint opt-in,
per-signal overrides, SDK disablement, and unavailable Collectors. On Unix a SIGTERM
test delays periodic exports, stops with an upload in flight, then verifies upload
completion and the final flush of all three signals.

The original Node-versus-Rust benchmark results predate this instrumentation; they
must not be presented as measurements of the instrumented version.
