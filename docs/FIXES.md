# Fixed defects

Each behavior fix is a separate unsigned commit, following the initial source import.

| Problem | Fix | Commit | Verification |
| --- | --- | --- | --- |
| Package edition inherited from absent workspace; Docker omitted root metadata | Explicit standalone edition/toolchain, locked build, correct runtime packaging | 75372fe | cargo check/build; Docker build and container E2E subsequently passed (see ../bench/DOCKER-E2E.md) |
| Hard-coded public upstream, double slash and project-specific provider label | Validated generic IMGPROXY_URL with safe path construction; static-env provider label | 4005f6f | URL regression tests; end-to-end fixture receives requests |
| Storage outage returned 500 | Log and bypass optional S3 cache | 8bf7d9f | Integration: S3 GET returns 503, image remains complete |
| Missing negotiated cache metadata | Shared image response builder sets Vary: Accept and immutable Cache-Control | 68e4d40 | Unit + integration checks on misses, hits and separate format variants |
| Failed cache writer terminated client stream | Decouple cache failure from image producer | 082a84f | Integration: S3 PUT rejects while client still receives exact bytes |
| Read failures became clean EOF and could publish partial images | RAM-only complete-body buffering, error propagation and length validation before upload | aef5f7c | Integration: truncated source fails and produces no PUT; cancellation produces no partial object; 16 MiB object caches fully |
| Invalid Content-Type conversion could panic | Report response-building error instead of unwrap | 04e82b4 | Strict Clippy; response builder handles invalid headers through Result |

Dependency cleanup in 8f444a3 removes unused AWS config/SSO/STS and transport dependencies.
No disk spool or configured object-size/concurrency cap is present. RAM consumption
is proportional to concurrent miss bodies and pending uploads, as requested.

## Compatibility and remaining behavior

- Cache keys match Node's path + raw Accept SHA-256 contract; existing objects can be reused.
- Paths and Accept negotiation are unchanged. Source query parameters must be encoded in the path.
- Rust uses unrestricted RAM buffering before background upload; Node tees to a live multipart-capable upload.
- Rust retains a 10-second total upstream timeout; Node's source has no explicit application timeout.
- No request coalescing, cache expiry/eviction or explicit readiness probe is added.
- Docker packaging has passed a local Linux/amd64 image build, eight container regression checks, and the real imgproxy/Garage flow. Remote CI has not run yet.
