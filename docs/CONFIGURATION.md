# Configuration

[Project overview](../README.md) · [Observability settings](OBSERVABILITY.md)

## Loading configuration

Configuration comes from process environment variables. Native startup also calls
`dotenv()`; an available `.env` supplies values that are not already set in the
process environment. Docker's `--env-file` supplies container environment variables;
the build excludes `.env` and does not bake credentials into the image.

Start with [`.env.example`](../.env.example). Required variables must be present.
Their validity and reachability are also subject to the SDK/backend: startup does
not perform a bucket probe or fetch a test image. `/healthz` is liveness only.

## Listener, imgproxy and storage

| Variable | Default / required | Meaning |
| --- | --- | --- |
| `LISTEN_ADDRESS` | `0.0.0.0:3000` | IP/socket bind address, including port |
| `IMGPROXY_URL` | Required | HTTP(S) upstream base URL; optional path prefix |
| `S3_DEFAULT_REGION` | Required | Region used to sign storage requests |
| `S3_ENDPOINT_URL` | Required | S3-compatible endpoint reachable from this process |
| `S3_BUCKET_NAME` | Required | Existing cache bucket |
| `S3_ACCESS_KEY_ID` | Required | Object-storage access key |
| `S3_SECRET_ACCESS_KEY` | Required | Object-storage secret key |

`IMGPROXY_URL` rejects non-HTTP(S) URLs, missing hosts, embedded credentials, query
strings and fragments. A trailing base-path slash is handled without adding an
extra separator. The incoming processing path remains encoded. The upstream
request has a fixed ten-second total timeout; there is no application setting to
change it in this version. `PORT` is not read; configure `LISTEN_ADDRESS`.

S3 requests use path-style addressing, static configured credentials, and request
checksums only when required. This is not the AWS default credential-provider
chain: setting only `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY` does not replace the
required `S3_*` variables. Credentials need object read/write access; bucket
creation and lifecycle administration belong to the operator.

Multiple replicas may share a bucket when source URLs, processing defaults and
output negotiation are compatible. Cache keys do not include service version,
upstream endpoint or storage endpoint. Use separate buckets or a deliberate
invalidation strategy when changing those semantics.

## Logs and telemetry

| Variable | Default | Meaning |
| --- | --- | --- |
| `RUST_LOG` | `info` | tracing log filter, including per-module filters |
| `LOG_FORMAT` | `json` | `json` or `text`; stdout stays enabled alongside OTLP |
| `SERVICE_VERSION` | Cargo package version | Default resource `service.version` |
| `OTEL_SERVICE_NAME` | `imgproxy-s3-cache-proxy` | Standard service-name override |
| `OTEL_RESOURCE_ATTRIBUTES` | SDK/default resource | Comma-separated standard resource overrides |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | Unset; export off | Shared Collector destination |
| `OTEL_EXPORTER_OTLP_PROTOCOL` | `http/protobuf` | `http/protobuf` or `grpc` |
| `OTEL_{TRACES,METRICS,LOGS}_EXPORTER` | Endpoint-dependent | `otlp` or `none` for each signal |
| `OTEL_SDK_DISABLED` | Unset | `true` disables export and span recording |

Signal-specific endpoint/protocol variables override shared settings. The SDK also
handles standard transport headers, TLS/certificate, timeout, compression, sampling
and batching settings. See [observability](OBSERVABILITY.md) for exact enablement
rules, HTTP endpoint paths, resource precedence, instrument names and shutdown.

Node, region and zone information is optional operator-supplied resource metadata.
No Fabric-specific topology is hard-coded. Keep credentials, source tokens and
other secrets out of telemetry attributes.

## Address examples

For native processes, use the actual listener addresses of imgproxy and storage.
For containers on a shared network, DNS names such as `http://imgproxy:8080` and
`http://storage:3900` can work when those services exist on that network. A
container's `localhost` is that container, not the Docker host. On Docker Desktop,
`host.docker.internal` addresses host services. Do not use fixture credentials or
hostnames from tests as deployment configuration.

## Rename compatibility

The previous package/executable/default service name was `imgproxy-proxy`. Update
launch scripts, image tags, `RUST_PROXY_BIN` overrides and module filters to the
new executable/crate name. The Rust module prefix is `imgproxy_s3_cache_proxy`.
Set `OTEL_SERVICE_NAME=imgproxy-proxy` explicitly if an operator needs to retain the
old telemetry service identity. Cache keys and metric instrument names are unchanged.
