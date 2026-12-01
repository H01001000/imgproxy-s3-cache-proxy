# Source provenance

imgproxy S3 Cache Proxy was extracted from the Rust proxy in
[H01001000/jh0project-openinary-stack](https://github.com/H01001000/jh0project-openinary-stack),
commit `25ab35233084db3f2b178a34566748f2e9c9ea4c`, directory `apps/imgproxy-proxy`.
The original AGPL-3.0 license is retained verbatim in [LICENSE](LICENSE).

Initial import commit `cd2bdca` preserved the upstream source and its known issues.
Later commits made the service independently buildable, fixed cache/streaming
behavior, added native OpenTelemetry, and renamed it to `imgproxy-s3-cache-proxy`.
See [CHANGELOG.md](CHANGELOG.md) and [the fix record](docs/FIXES.md).

Historical reports retain the original package/image names and source revisions.
They describe the versions actually measured, rather than the current version.
The Node benchmark baseline still reads the original monorepo directory
`apps/imgproxy-proxy/src`; that is an input to the comparison, not this crate's name.
