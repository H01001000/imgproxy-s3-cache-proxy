# Docker build and end-to-end verification

Verified at 2026-12-01T10:10:05.921Z on Docker Desktop Linux/amd64 (Docker Engine 29.8.2).

## Build identity

- Runtime source: commit `3e3b4c8` (test/documentation changes do not alter the image source).
- Build: `docker build --progress=plain --tag imgproxy-proxy:e2e-3e3b4c8 .`
- Tested image: `sha256:2429ff4df8986f987db9f9a596b483eec133dbac20cb8cc0137a0ce17d933bbd`.
- Image size: 151015841 bytes.
- Build succeeded with the committed lockfile and Rust 1.95.0; no Dockerfile changes were needed during validation.

## Checks actually performed

Eight existing regression checks ran against the container: cache miss/hit bytes and headers, Accept variants, upstream 404, S3 read outage, rejected S3 upload, truncated upstream, 16 MiB caching, and client cancellation.

- container health endpoint.
- unprivileged UID/GID with read-only root and no mounts.
- real imgproxy transforms 128x64 source PNG to 32x16 PNG.
- same URL negotiates distinct format variants from Accept.
- complete images uploaded through authenticated Garage S3 API.
- all three images served byte-for-byte from Garage while imgproxy is stopped.

The real flow used authenticated, disposable Garage S3 storage, not the synthetic S3 fixture. PNG and WebP variants were fetched at the same processing URL. All three objects remained byte-identical with imgproxy stopped, demonstrating actual cache reads.

## Supporting image identities

| Component | Image | Digest |
| --- | --- | --- |
| source | `node:24-bookworm-slim` | `sha256:f3690d9da7fcdea20facb2f14f08cbd0f6e442164d8b4bae44f11e850597b48f` |
| engine | `darthsim/imgproxy:latest` | `sha256:bb92abeee384405772c5b07b0b74284630501b4a94b30c6d3d553987f7eb7c6c` |
| storage | `dxflrs/garage:v2.1.0` | `sha256:4c9b34c113e61358466e83fd6e7d66e6d18657ede14b776eb78a93ee8da7cf6a` |

## Outcome and remaining scope

- Passed: image build, eight container regressions, six real-stack assertions.
- Proxy ran as UID/GID 65532, read-only root filesystem, no mounts. Image caching remained RAM-only.
- Only localhost test ports were published. Garage data was tmpfs; no production endpoints or credentials were used.
- Test containers/networks and the temporary Garage RPC configuration were removed. Local images/build cache and Docker Desktop remain available.
- Earlier MinIO image pulls failed (Docker Hub unavailable; Quay unauthorized); the completed real test used the official Garage image instead.
- No remote CI, registry push, production rollout, multi-node deployment, or ARM64 build was performed.
- To roll back test tooling, revert its focused commit; the runtime source and original monorepo were unchanged by this validation.

Raw image identities and assertions: [docker-e2e-results.json](docker-e2e-results.json). Reproduction instructions: [README.md](README.md#docker-end-to-end-checks).
