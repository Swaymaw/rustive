# Workbench Lab v0.6 benchmark baseline (retained for comparison)

Measured December 16, 2026 on a Linux x86-64 cloud host (AMD EPYC 9V74, nine logical CPUs available to the harness), Rust 1.85.1 debug build, Node 24.24.0, loopback HTTP. The worker used offline cached crate sources but a fresh build directory for each workload. No dedicated CPU affinity, release optimization or filesystem-cache flush.

## Reproduce

```sh
cargo build --locked
node bench/bench.cjs > bench/results.local.json
```

`RNB_BINARY` optionally selects another binary. The harness starts a fresh server for each workload, constructs a deterministic whitespace-separated fixture, and executes the same five Rust cells and one Markdown cell for both sizes. The input files were 11,878 and 290,000 bytes. It checks that Run All executes only the five Rust cells, a warm report reuses four prerequisites, and a changed threshold still reuses the source data load.

- **Startup:** spawn to completed first HTTP HTML download.
- **Cold Run All:** first batch after startup, including native source checks, compiling a fresh worker, executing the five Rust cells and reading the HTTP response.
- **Open / warm report / warm Run All:** each measures HTTP wall time, including reading the response body. Repeated after earlier requests, sequentially.
- **Edit-to-report:** source save plus report rerun after a changed threshold. Includes worker rebuild after changing Rust; asserts the loader is reused.
- **Response bytes:** entire warm report JSON body, no headers. **RSS:** one idle sample of the Rust server process after the workload, excludes Cargo and worker descendants. Not peak memory.
- **Distributions:** nearest-rank latency summary, not a production estimate. Each cold/startup number is a single observation. The p95 from eight Run All samples is just the maximum; compare trends rather than small differences. Full min/max are in [bench/results.json](bench/results.json).

## Observations

- Fresh compilation dominated: about 19–20 seconds on both workloads; size barely moved that cost. Rebuilding after a threshold edit was about 1.3–1.4 seconds, even though data stayed cached.
- Warm report medians were 43–47 ms; warm Run All rose from 80 ms to 375 ms with more values. A 456 ms report outlier on the larger workload illustrates the spread behind the median.
- The small notebook sent **more** JSON (44.4 KiB vs 3.3 KiB), because small cached values were embedded as previews while large ones were abbreviated. This is a UI payload policy, not lower storage use for the large workload.
- Browser usage was checked with scripted Chromium tasks for path selection, moving, editing, undo and keyboard navigation at desktop and narrow widths. There was no human usability panel or measurement of browser paint time. See [plans.md](plans.md) for the next experiments.

This is the measured v0.6 baseline, not a new claim about v0.7 performance.
