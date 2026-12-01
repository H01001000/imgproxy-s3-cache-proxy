# HTTP and caching

[Project overview](../README.md) · [Architecture](ARCHITECTURE.md)

## Routes

| Route | Meaning |
| --- | --- |
| `GET /healthz` | Process liveness; returns 200 without checking storage or imgproxy |
| `GET /unsafe/{path}` | imgproxy processing path, with cache lookup and fallback |

The implementation registers Axum GET routes, which also support HEAD. Cache
population requires consuming a complete response body, so use GET to prime or
verify the image cache. There is no signed-path route, upload API, cache-control
administration API, readiness probe, or Prometheus scrape endpoint.

An image request could look like:

```sh
curl --fail --output resized.webp \
  'http://127.0.0.1:3000/unsafe/rs:fit:800:800/plain/https://images.example.com/photo.jpg@webp'
```

Replace the example source with an image that your imgproxy instance can access.
Imgproxy owns transformation syntax, allowed sources, encoders and image limits.
The wrapper does not parse or normalize processing options.

## Upstream request

The proxy appends the full URI path to `IMGPROXY_URL`, preserving an optional base
prefix. It forwards `Accept` and propagates W3C trace context/baggage. Arbitrary
request headers, cookies, authorization, Range and conditional headers are not
forwarded. The HTTP client's normal redirect behavior applies.

Top-level query strings are neither forwarded nor included in the cache key.
Do not use `?v=2` on the proxy URL to invalidate a cached image. Source URL query
parameters must be represented inside the imgproxy path according to its URL
encoding rules.

## Storage key and object metadata

```text
key = lowercase_hex(SHA256(uri_path_bytes || raw_accept_header_bytes))
```

A missing `Accept` value contributes an empty string. Equivalent but differently
written Accept values produce different keys. The scheme matches the original
Node proxy. No service name, node identity, upstream URL or version is included.

The object body is the complete processed response. Stored metadata includes its
Content-Type. There is no proxy-maintained object TTL, cache index, tag list or
invalidation endpoint. Bucket lifecycle and deletion are external operations.

## Response metadata

Both cache hits and successful fresh image responses include:

```http
Vary: Accept
Cache-Control: public, max-age=31536000, immutable
Content-Type: <stored or upstream content type>
```

The proxy does not forward upstream ETag, Last-Modified, Cache-Control, Range or
other general response headers. A stored object is served with status 200.
Upstream 4xx/5xx statuses are returned without creating a cache object. This proxy
is intended for ordinary complete image responses; it is not a general HTTP cache.

The immutable policy assumes versioned source URLs. Changing the bytes at an
unchanged source URL does not automatically refresh stored objects or downstream
browser/CDN caches. Changing imgproxy defaults may also require a new source/path
version or explicit cache invalidation.

A CDN must preserve negotiated format variants. Verify its cache key/format policy
rather than assuming every CDN honors arbitrary `Vary: Accept` behavior. Explicit
output-format paths can simplify downstream caching when appropriate.

## Failure behavior

| Condition | Delivery and cache behavior |
| --- | --- |
| S3 object exists | Stream stored bytes; no upstream transformation |
| S3 NoSuchKey | Fetch imgproxy and attempt a complete-body cache fill |
| Other S3 lookup error | Log WARN once and bypass the cache |
| Upstream 4xx/5xx | Preserve the upstream status; no cache upload |
| Upstream transport failure | Return an error response; current handler maps transport failures to 500 |
| Upstream body read/length failure | Fail the body and discard the incomplete RAM copy |
| Client cancels an incomplete body | Drop the stream/copy; no partial object is uploaded |
| Cache PutObject fails | Log WARN; the completed client response is unaffected |
| Collector is unavailable | Image handling continues; telemetry may be dropped after SDK retries/queue limits |

After response headers have been sent, body errors terminate delivery; the proxy
cannot replace the already-sent HTTP status with a new error status. Complete-body
integrity checks validate HTTP completion, not image decoding or source freshness.

## Validate a deployment

1. Check `/healthz` for process availability.
2. Fetch a known image with a processing path unique to the test; verify bytes,
   Content-Type, Vary and Cache-Control.
3. Wait for a successful cache-upload log, then repeat the identical path and raw
   Accept value. Confirm a cache-hit log and identical bytes.
4. Repeat the same negotiated URL with another supported Accept value and verify
   the expected output type and independent cache entry.

The disposable [real E2E test](../bench/real-e2e.mjs) additionally stops its test
imgproxy instance before the second read, proving that the cached bytes can be
served from Garage independently of the engine.
