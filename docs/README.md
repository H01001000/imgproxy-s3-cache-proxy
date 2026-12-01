# Project documentation

Start with the [project overview](../README.md).

| Guide | Use it for |
| --- | --- |
| [Architecture](ARCHITECTURE.md) | Service boundaries, request flow, module map and lifecycle |
| [Configuration](CONFIGURATION.md) | Environment variables, defaults, storage access and renamed identities |
| [HTTP and caching](HTTP-AND-CACHING.md) | Routes, cache keys, headers, errors and invalidation |
| [Observability](OBSERVABILITY.md) | Native OTel instruments, transport, identity, correlation and flush |
| [Operations](OPERATIONS.md) | Docker, capacity, access, upgrades and troubleshooting |
| [Development](../CONTRIBUTING.md) | Builds, tests, CI and contribution boundaries |
| [Verification and benchmarks](../bench/README.md) | Fixture setup, reproduction and measured limitations |
| [Extraction fixes](FIXES.md) | Original defects and individual fixing commits |

[CHANGELOG.md](../CHANGELOG.md) records changes. [NOTICE.md](../NOTICE.md) records
source provenance and [LICENSE](../LICENSE) contains the license terms.

Historical files under `bench/` retain the source names, commands and image IDs
that were actually measured. Their snapshots do not automatically describe newer
source, instrumentation, package names or performance.
