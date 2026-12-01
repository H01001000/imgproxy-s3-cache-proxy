# Rename and documentation verification

Runtime source: `6e9ddb5a818414a3900877c3492b3cc3c77cc299`. Project/package/executable: `imgproxy-s3-cache-proxy`.
Local checkout: `C:\Users\Heihe\Downloads\imgproxy-s3-cache-proxy`.

## Checks performed

- Rust formatting and strict Clippy passed.
- Renamed Windows release tests passed: six unit/configuration tests and four typed OTLP integration tests.
- Eight native image regressions passed using the renamed executable.
- Docker build passed with the renamed COPY path and CMD.
- Eight runtime-container regressions and six real imgproxy/Garage assertions passed.
- Docker CMD is `["imgproxy-s3-cache-proxy"]`, user `65532:65532`.
- Test containers/networks were removed; the old local checkout folder no longer exists.
- Documentation links were checked against the local files and heading anchors.

Tested image: `imgproxy-s3-cache-proxy:local` (`sha256:036188fad113ff458a3923e2bb51af4a261d71aa114e70fa7be7ea03c1ce93f9`), 155273877 bytes.
Raw runtime evidence: [rename-docker-e2e-results.json](rename-docker-e2e-results.json).

The earlier Linux SIGTERM verification remains recorded in [OTEL-VALIDATION.md](OTEL-VALIDATION.md).
This rename did not rerun ARM64 or remote CI. No production rollout, registry push,
or GitHub repository rename was performed. Cache keys and metric instrument names
are unchanged; default service/instrumentation identities now use the new name.

Historical measurements retain their original source names and image identities.
The pre-OTel performance comparison was not rerun for this rename.
