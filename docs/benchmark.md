# Native Rust benchmark

This benchmark measures what a user waits for when running notebook cells against a local Workbench Lab server. It is an integration benchmark over loopback HTTP, **not** a microbenchmark of the Rust state store. The results do not compare against the previous disk-backed cache.

## Reproduce

From the repository root, with Rust/Cargo and Node.js 24 installed:

```bash
cargo build --release --locked
RNB_BINARY="$PWD/target/release/workbench-lab" RNB_BENCH_PROFILE=release \
  node bench/bench.cjs > /tmp/workbench-native-bench.json
```

If you set `CARGO_TARGET_DIR`, point `RNB_BINARY` to the corresponding executable instead. Use the `.exe` extension on Windows. The script starts new Lab processes on OS-selected loopback ports, creates temporary workspaces and state directories, and cleans them up. It has no browser or npm dependency. Use a quiet machine if comparing runs; keep the input, toolchain, app and worker build profiles, and OS consistent.

## What is timed

| Phase | Timed boundary | Samples per input |
| --- | --- | ---: |
| Start Lab | Process launch to first HTML response and token extraction | 4 |
| Open notebook | HTTP request/response, parsing and opening an ordinary `.rs` file | 4 |
| Cold producer, empty cache | Run Cell 1 in the first session with an empty dependency cache: build the shared environment, compile and load the cell, read and parse the file | 1 |
| Cold producer, cached environment | The same in a new session and worker that reuses the compiled environment, as a restart or second notebook would | 3 |
| Warm consumer save | Save only Cell 2 with a different filter threshold each time | 20 |
| Warm consumer run | Run only that changed Cell 2; includes compiling/loading that cell and reading Cell 1's resident vector | 20 |
| Warm edit + run | Sum of those two request durations per edit | 20 |
| Run All | Explicitly run both cells in notebook order in the same warm session | 5 |

There are two synthetic text inputs (4,096 and 100,000 integers). Cell 1 loads the text, parses it into a `Vec<u32>`, and appends one marker byte as an observable side effect. Cell 2 filters that vector and prints the count and sum. Every warm result is checked against an independent JavaScript calculation. The benchmark also requires Lab to report only Cell 2 as having run, Cell 1's native run counter to remain at one, and the marker to remain exactly one byte. Each explicit Run All must report both cells and append exactly one byte. The script fails instead of producing a report if any check fails. It does not time fixture creation or verification.

## Measured results

<!-- BENCHMARK_RESULTS -->
Workbench Lab 0.11.0 (release), macOS 25.6.0 arm64, Apple M3 Pro (11 available logical CPUs), Node.js v26.8.2, rustc 1.94.0 (4a4ef493e 2026-03-02), cargo 1.94.0 (85eff7c80 2026-01-15). Measured 2026-12-17T05:03:30.733Z.

| Phase | 4,096 integers p50 / p95 | 100,000 integers p50 / p95 |
| --- | ---: | ---: |
| Start Lab | 20.2 / 31.8 ms | 21.8 / 22.8 ms |
| Open notebook | 1.9 / 2.1 ms | 1.6 / 2.2 ms |
| Cold producer, empty cache | 1,859.7 / 1,859.7 ms | 1,858.7 / 1,858.7 ms |
| Cold producer, cached environment | 616.8 / 688.9 ms | 616.8 / 800.2 ms |
| Warm consumer save | 7.2 / 7.9 ms | 6.4 / 8.6 ms |
| Warm consumer run | 605.2 / 715.3 ms | 553.4 / 659.9 ms |
| Warm edit + run | 612.4 / 721.6 ms | 559.6 / 665.5 ms |
| Run All | 1,143.5 / 1,163.2 ms | 1,140.9 / 1,244.1 ms |

Input sizes: 11,878 and 290,000 bytes. All 40 warm consumer edits produced the expected output without rerunning the producer. All 10 explicit Run All calls reran it exactly once per call.

### Same machine, before and after the cached environment

Medians from release builds of v0.10.3 and v0.11.0 run back to back on the machine above. In v0.10.3 every session compiled its own dependency environment.

| Phase (median, 4,096 / 100,000 integers) | v0.10.3 | v0.11.0 |
| --- | ---: | ---: |
| Cold producer, new session | 1,945.8 / 2,001.0 ms | 616.8 / 616.8 ms (cached environment) |
| Warm consumer run | 572.2 / 622.3 ms | 605.2 / 553.4 ms |
| Run All | 1,261.2 / 1,263.1 ms | 1,143.5 / 1,140.9 ms |

The previous report measured v0.10.2 on a Linux x64 Xeon host: warm edit + run 211 / 239 ms and cold producer 1,299 / 1,038 ms medians. Absolute times are not comparable across those hosts; compare runs from one machine.
<!-- /BENCHMARK_RESULTS -->

The complete per-observation timings, outputs, and environment record are in [bench/results.json](../bench/results.json). Durations are milliseconds, from Node's monotonic timer; medians are ordinary medians and p95 uses nearest rank. With one empty-cache sample, three cached cold samples or five Run All samples, p95 is the maximum observed, not a stable tail estimate. Each workload uses its own temporary cache directory.

## Scope and limitations

- The release profile applies to the Workbench executable. The native worker builds its bridge with Cargo’s default development profile and invokes rustc without an optimization flag for generated cell wrappers. Each session gets a new worker and scratch directory; only the compiled dependency environment is shared through the cache. This is **not** a cleared OS filesystem cache, package cache, or new host.
- Includes local transport, JSON decoding, and actual cell compilation/loading and execution. Excludes browser rendering/input latency, installation, remote network latency, and dependency download.
- These single-host measurements do not predict other operating systems, GPU, heavy Cargo dependencies, or production workload timing. They show that an unchanged producer wasn't rerun; they do not isolate the cost of the producer or establish a comparative speedup.
- No CPU affinity or cache flushing was used. A shared host can introduce scheduling noise.
