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
| Start Lab | Process launch to first HTML response and token extraction | 3 |
| Open notebook | HTTP request/response, parsing and opening an ordinary marked `.rs` file | 3 |
| Cold producer | Run Cell 1 in a fresh session and private build directory, including first bridge/cell build and loading, file read and parse | 3 |
| Warm consumer save | Save only Cell 2 with a different filter threshold each time | 20 |
| Warm consumer run | Run only that changed Cell 2; includes compiling/loading that cell and reading Cell 1's resident vector | 20 |
| Warm edit + run | Sum of those two request durations per edit | 20 |
| Run All | Explicitly run both cells in notebook order in the same warm session | 5 |

There are two synthetic text inputs (4,096 and 100,000 integers). Cell 1 loads the text, parses it into a `Vec<u32>`, and appends one marker byte as an observable side effect. Cell 2 filters that vector and prints the count and sum. Every warm result is checked against an independent JavaScript calculation. The benchmark also requires Lab to report only Cell 2 as having run, Cell 1's native run counter to remain at one, and the marker to remain exactly one byte. Each explicit Run All must report both cells and append exactly one byte. The script fails instead of producing a report if any check fails. It does not time fixture creation or verification.

## Measured results

<!-- BENCHMARK_RESULTS -->
Workbench Lab 0.10.2 (release), Linux x64 (kernel 6.18.64), INTEL(R) XEON(R) PLATINUM 8573C (9 available logical CPUs), Node.js v24.24.0, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). Measured 2026-12-16T14:19:29.666Z.

| Phase | 4,096 integers p50 / p95 | 100,000 integers p50 / p95 |
| --- | ---: | ---: |
| Start Lab | 31.8 / 39.8 ms | 17.2 / 124.0 ms |
| Open notebook | 46.2 / 54.3 ms | 47.9 / 126.9 ms |
| Cold producer | 1,299.0 / 1,313.3 ms | 1,038.0 / 1,299.0 ms |
| Warm consumer save | 5.1 / 9.0 ms | 5.4 / 21.4 ms |
| Warm consumer run | 202.4 / 263.5 ms | 232.1 / 433.7 ms |
| Warm edit + run | 211.2 / 268.0 ms | 239.4 / 439.7 ms |
| Run All | 403.3 / 464.4 ms | 509.9 / 843.4 ms |

Input sizes: 11,878 and 290,000 bytes. All 40 warm consumer edits produced the expected output without rerunning the producer. All 10 explicit Run All calls reran it exactly once per call.
<!-- /BENCHMARK_RESULTS -->

The complete per-observation timings, outputs, and environment record are in [bench/results.json](bench/results.json). Durations are milliseconds, from Node's monotonic timer; medians are ordinary medians and p95 uses nearest rank. With three cold samples or five Run All samples, p95 is the maximum observed, not a stable tail estimate.

## Scope and limitations

- The release profile applies to the Workbench executable. The native worker builds its bridge with Cargo’s default development profile and invokes rustc without an optimization flag for generated cell wrappers. Each fresh session starts with a fresh private build directory, **not** a cleared OS filesystem cache, package cache, or new host.
- Includes local transport, JSON decoding, and actual cell compilation/loading and execution. Excludes browser rendering/input latency, installation, remote network latency, and dependency download.
- These Linux-host measurements do not predict macOS, GPU, heavy Cargo dependencies, or production workload timing. They show that an unchanged producer wasn't rerun; they do not isolate the cost of the producer or establish a comparative speedup.
- No CPU affinity or cache flushing was used. A shared host can introduce scheduling noise.
