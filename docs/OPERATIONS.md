# Operations

[Project overview](../README.md) · [Configuration](CONFIGURATION.md) · [Observability](OBSERVABILITY.md)

## Prepare the dependencies

Provide an imgproxy service and an existing S3-compatible bucket. The cache service
must resolve and reach both endpoints. The bucket should be dedicated to responses
whose source URLs and imgproxy settings share the same cache semantics.

Grant the service object reads and writes within that bucket. For AWS IAM these
are the GetObject/PutObject permissions used by the application; other providers
have their own equivalent bucket grants. The proxy does not list buckets, create
buckets, configure lifecycle rules or delete objects. The real E2E flow verifies
Garage compatibility with an authenticated read/write key. Do not assume every
S3-compatible backend behaves identically without testing it.

Application configuration supplies an access/secret pair directly. The AWS default
credential chain and session-token configuration are not wired into this version.
Keep credentials in deployment secrets/environment, outside Git, logs and telemetry.

## Build and start a container

```sh
docker build -t imgproxy-s3-cache-proxy:local .
docker run --detach --name imgproxy-s3-cache-proxy \
  --read-only --env-file .env --stop-timeout 30 \
  -p 127.0.0.1:3000:3000 imgproxy-s3-cache-proxy:local
```

This example publishes only on the host loopback interface. Configure your own
edge/routing boundary if external clients need access. Use an appropriate Docker
network with `--network <existing-network>` when reaching other containers by DNS
name. `IMGPROXY_URL=http://imgproxy:8080` only works when `imgproxy` actually exists
and is reachable on that network. On Docker Desktop, host services can use
`host.docker.internal`; container localhost refers to the container itself.

The image has a Debian slim runtime, CA certificates, OpenSSL runtime support and curl for orchestrator HTTP health probes.
Its entrypoint is `imgproxy-s3-cache-proxy`; it runs as `65532:65532` and listens on
`0.0.0.0:3000` by default. It needs no writable image-cache directory or volume.
The application supports a read-only root filesystem. Do not change the container
listener to loopback if it must accept Docker-published traffic.

```sh
docker logs --tail 100 imgproxy-s3-cache-proxy
curl --fail http://127.0.0.1:3000/healthz
```

There is no Dockerfile HEALTHCHECK or dependency-readiness endpoint. Integrate
liveness and an actual image check according to your orchestrator's conventions.
For a full delivery check, follow [HTTP and caching](HTTP-AND-CACHING.md#validate-a-deployment).

## Capacity and access

Misses retain full images in RAM until their uploads finish or fail. There is no
configured size/concurrency cap, disk spill, miss coalescing or local eviction.
Slow storage and concurrent large misses can increase memory sharply. Monitor
process/container memory and the active request/upload metrics. Backend object
size limits and available memory still apply even without an application cutoff.

This service accepts `/unsafe/...` requests without authentication, signature
validation or rate limiting. It also enables permissive CORS origins. Restrict
who can reach it and what imgproxy can fetch using your upstream/edge controls.
Do not interpret CORS as caller authentication or a source-access policy.

The immutable cache policy requires versioned source/processing URLs or deliberate
invalidation. Bucket lifecycle rules affect stored objects, not copies already
held in browsers/CDNs. Purging or sharing a bucket is an operator decision; the
application performs no automatic data cleanup.

## Shutdown

```sh
docker stop --time 30 imgproxy-s3-cache-proxy
```

SIGINT and SIGTERM drain HTTP work, give background uploads five seconds, cancel
and join remaining uploads, then allow a separate five-second telemetry flush.
HTTP drain has no global application deadline; storage operations use SDK behavior.
The 30-second example is a starting point, not a guarantee for every active workload.
Configure the orchestrator grace period for your actual request/storage timeouts.
A forced kill may lose cache fills and buffered telemetry; they are not durable jobs.

## Upgrade and rollback

Build and identify a new local image from the intended source revision. Verify it
with disposable dependencies before replacing an existing service. Preserve the
previous image reference and application configuration for rollback. Do not change
source identity, cache-key semantics and bucket lifecycle together without a clear
cache migration plan.

The rename changes the Cargo package, executable, Docker command and default OTel
service name. It does not change cache keys or metric instrument names. Update
launch commands/module log filters; use OTEL_SERVICE_NAME explicitly if retaining
an established service identity matters to existing dashboards.

Publishing images, modifying monitoring backends and production rollout are
separate from building or testing this repository.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Startup exits immediately | Required variables, valid LISTEN_ADDRESS, IMGPROXY_URL, LOG_FORMAT and explicit OTel settings; read startup stderr/stdout |
| Health works but images fail | Health is liveness only; verify actual upstream/storage DNS, network, credentials and bucket |
| Cache bypass warning on every request | Storage endpoint, bucket/region, object-read grants and backend errors; images may still come from imgproxy |
| Cache upload warnings | Object-write grants, provider response limits, storage availability; delivery may already have succeeded |
| Every repeated request misses | Wait for async upload; compare the exact path and raw Accept value; inspect failed-upload logs |
| Images appear stale | Immutable URLs, bucket sharing, unchanged processing paths and downstream caches |
| Wrong output format through a CDN | Cache-key/Accept policy, Vary handling and explicit format options at each layer |
| Response terminates after headers | Upstream/storage body read failure or client disconnect; check operation traces and result counters |
| High RSS | Concurrent misses, object sizes, slow/pending uploads; there is no disk fallback or built-in memory cap |
| No OTLP data | Endpoint enablement, signal `none`, SDK disablement, protocol and full HTTP signal paths |
| Old telemetry service disappears | Rename changed the default service.name; configure OTEL_SERVICE_NAME or update dashboard filters |

Use cache request hashes and trace IDs in logs to correlate work. Metric dimensions
are intentionally bounded and do not include source URLs or cache hashes.
