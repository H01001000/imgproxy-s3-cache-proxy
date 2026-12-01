# Measured results

2026-12-01T09:08:12.565Z; win32 10.0.26200; AMD Ryzen 9 3950X 16-Core Processor            ; 32 logical CPUs.

Node v24.21.0; rustc 1.95.0 (59807616e 2026-04-14); concurrency 16; 3s per run; 3 repetitions.

Node source commit: 061db3b93df0af60db78a3db8c5a036cb7218e69. Rust implementation commit: 3d6f75f88b554b161e947554d6f47e7534d88e7a.

Medians across repetitions; each p95 is calculated within its run.

| Payload | Cache | Node req/s | Rust req/s | Rust / Node | Node p95 ms | Rust p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 32 KiB | hit | 870 | 2101 | 2.42x | 23.11 | 11.56 |
| 32 KiB | miss | 298 | 1076 | 3.61x | 77.91 | 19.51 |
| 256 KiB | hit | 304 | 554 | 1.82x | 78.08 | 52.89 |
| 256 KiB | miss | 138 | 270 | 1.96x | 175.68 | 83.33 |
| 2048 KiB | hit | 45 | 53 | 1.18x | 557.72 | 434.82 |
| 2048 KiB | miss | 23 | 40 | 1.70x | 789.47 | 616.43 |

| Payload | Cache | Node peak RSS MiB | Rust peak RSS MiB | Node CPU ms/request | Rust CPU ms/request |
| --- | --- | ---: | ---: | ---: | ---: |
| 32 KiB | hit | 114.9 | 17.2 | 1.247 | 0.470 |
| 32 KiB | miss | 157.5 | 19.1 | 3.893 | 0.922 |
| 256 KiB | hit | 152.5 | 24.0 | 4.248 | 1.793 |
| 256 KiB | miss | 174.7 | 28.1 | 8.125 | 3.626 |
| 2048 KiB | hit | 154.1 | 52.4 | 30.142 | 18.350 |
| 2048 KiB | miss | 162.7 | 53.2 | 53.676 | 23.204 |

51719 successful measured requests, 0 response errors. Fixture counts were asserted: every hit read storage without upstream work; every miss fetched upstream and attempted its cache write.

These are synthetic localhost proxy measurements, not image-encoding or production-fleet benchmarks. Misses compare Node's live S3 tee against Rust's complete-body RAM buffering and background upload. Peak RSS includes startup and warmup. See README.md and results.json for limitations, raw runs and baseline source hashes.
