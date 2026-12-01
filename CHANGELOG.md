# Extraction fixes

## Standalone packaging
- Replace inherited Cargo edition with explicit package metadata and pin Rust 1.95.0.
- Build with the committed lockfile; Docker includes the manifest, lockfile and source.
- Use a glibc runtime with CA certificates/OpenSSL and an unprivileged user.
- A local Docker build requires a running Docker daemon; it is not available on this host.
