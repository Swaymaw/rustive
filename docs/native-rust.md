# Native Rust: real Rust cells, live values

![Native Rust architecture: the notebook is compiled against one private environment; each selected cell module runs in one resident child process and accesses owned values through type-checked bindings.](native-rust.svg)

Workbench uses one runtime for all plain `.rs` notebooks. It compiles cells with `rustc` against the standalone environment or your chosen Cargo kernel, and retains actual Rust values for the life of the notebook session. The kernel selector chooses dependencies, not an execution mode. Candle is one example, not a special Workbench adapter. JSON carries app requests and results, not tensor or value checkpoints.

## Open the Candle example

From the extracted Workbench source:

```sh
cargo install --path . --locked
cargo fetch --locked --manifest-path examples/candle/Cargo.toml   # optional: download ahead of time
workbench-lab lab examples/candle --port 8765
```

In Lab, choose **Register Cargo kernel** and select `examples/candle/Cargo.toml`. Open `src/main.rs` and select **workbench-candle-example**, or the name you used for the registered kernel. Run **Produce** once, then **Consume**. The consumer prints `20`. It is ordinary Candle code:

```rust
use candle_core::{Device, Tensor};

fn main() -> candle_core::Result<()> {
    // %% Produce
    let device = Device::Cpu;
    let a = Tensor::arange(0f32, 6f32, &device)?.reshape((2, 3))?;
    let b = Tensor::arange(0f32, 12f32, &device)?.reshape((3, 4))?;
    let c = a.matmul(&b)?;
    // %% Consume
    println!("{}", c.get(0)?.get(0)?.to_scalar::<f32>()?);
    Ok(())
}
```

No marker is required. Plain `// workbench: native`, `// workbench: candle` and `// workbench: candle cpu` comments remain compatible but do not switch kernels. A legacy GPU-suffixed Candle marker reports an error: remove it and express the device in normal Rust and the project's Cargo manifest. Previous JSON checkpoints do not become native values; run the producers again in this release.

### Terminal access

For external dependencies, supply the Cargo manifest before the command:

```sh
workbench-lab examples/candle/src/main.rs --manifest-path examples/candle/Cargo.toml run-all
```

Omit `run-all` from the same command to start an interactive session; then use `run 1` and `run 2` in that session. Separate CLI invocations, and terminal and browser sessions, do not share live values. The former `--native` flag is accepted as a compatibility alias; it does not select a different runtime.

The example runs without Workbench too:

```sh
cargo run --locked --manifest-path examples/candle/Cargo.toml
```

Native Lab builds project the selected package into a private host-target Cargo build. The build itself runs offline against Cargo’s download cache (`~/.cargo/registry`). If a crate is missing there, Workbench runs `cargo fetch` once for your platform and builds again, so each crate is downloaded at most once per machine and the compiled environment is then reused from the Workbench cache. The first run can take minutes for a large dependency such as Candle. To work fully offline, fetch ahead of time and set `CARGO_NET_OFFLINE=true` (or Cargo’s `net.offline` setting); Workbench then reports what is missing instead of downloading. Workbench itself does not install CUDA or Metal system libraries. For an example with external dependencies, register its Cargo manifest in Lab or pass it to the terminal command; Standalone Rust does not automatically import neighboring dependencies.

## What happens on edit or run?

| Action | Native Rust behavior |
|---|---|
| Run a selected cell | Compile its execution wrapper with real Rust and execute only the selected cell in the worker. Producer bodies can be included as type witnesses, but the worker does not call them to reconstruct missing state. |
| Edit and run a consumer | Compile the changed consumer and read current inputs from the worker’s typed slots. The upstream cells do not run. |
| Edit a producer | Mark dependent results stale. Last output may remain visible, but it is not a current binding. A plain consumer run reports the missing or stale producer. |
| Explicitly rerun a producer | Publish the new value on success. Change the example’s producer to `let c = (&a + 1f64)?.matmul(&b)?;` and run Produce and Consume to change `c[0,0]` from 20 to 32. |
| Stop (■) while compiling | Cancel the compile. Live values are kept. |
| Stop (■) while a cell runs | Native code cannot be interrupted safely mid-call, so the worker is ended and its values are discarded, as on restart. Run all stops too. |
| Restart the session | Discard the live worker and its values; run the producers again. The source file stays unchanged. |

In a cell’s **⋯** menu, **Run prerequisites and cell** runs missing or stale dependencies before the selected cell, reusing current ones. **Run all** explicitly executes the notebook in source order. Neither action is implicit in single-cell **Run**. Undo and redo edit source, not past side effects. When a cell advances an imported file cursor or mutates a resident value, the next consumer can see the changed state. A later execution error is not a transaction rollback. The dependency graph tracks source references, not arbitrary changes through aliases or external I/O. If another consumer needs to reflect a mutation, rerun it explicitly. If you need a fresh starting value, rerun its producer or restart the session.

## What stays native?

1. **One cached build environment.** Workbench projects the selected Cargo package into a private build and builds a shared Rust library, `__wb_env`. The notebook worker and the separately compiled cell modules use that exact dependency build and the same local Rust toolchain. The build is cached by toolchain and dependency set, so restarts, other notebooks and later Lab sessions reuse it; a toolchain or dependency change selects a new entry.
2. **Owned values stay in the child.** The worker stores each binding in its own slot, backed by Rust’s type-erased `Any`. A cell takes its inputs out as ordinary locals and stores them back when it ends, even after an error or panic. Generated bindings retrieve them through checked downcasts; arbitrary tensors and Rust structs are not serialized or cast blindly from untyped addresses. Native modules stay loaded for the worker’s lifetime so an old value can still use the loaded code it depends on. A session accepts up to 256 loaded modules before it asks for a restart.
3. **A narrow loader boundary.** The generated `extern "C"` entry uses an opaque pointer to the notebook state **inside the same worker process**. The Workbench UI and supervisor receive status, text output and diagnostics, not that pointer or any GPU device address. This is a private, same-build contract, not a general-purpose stable Rust ABI or an API for third-party native modules.

New cell code is checked by the Rust compiler, but notebook exports and imports are still generated. Inputs behave like locals: a cell may mutate, borrow or move them. A moved input is reported as consumed by that cell, and a binding that borrows from its own cell (such as `let s = owned.as_str();`) stays inside that cell; later cells explain both cases. Experimental limits include unusual Cargo layouts and build flags that do not project into the private host build, inferred types that cannot be shared across module boundaries, and closures that capture by reference or fall outside supported forms. Prefer owned bindings for values other cells use. For a custom type used across cells, define it in the registered project’s library or an ordinary Cargo dependency so both modules use the same type identity. Not every valid Rust program can be partitioned at arbitrary cell boundaries; a regular Cargo run remains the standalone correctness check. No user-authored `unsafe` is required.

A producer compiles independently. If a literal has no local type context, Rust may default `let limit = 2;` to `i32`, while a later cell expects `usize`. Workbench reports the mismatch instead of casting or rerunning the producer. Write `let limit: usize = 2;` (or `2usize`), then rerun the producer explicitly.

## CPU, Metal and CUDA

Choose the device in **your Rust code**, and enable the correct backend on **your Cargo dependency**. For Candle, that means `Device::Cpu` on CPU, `Device::new_metal(0)?` with Candle’s `metal` feature on a compatible Mac, or `Device::new_cuda(0)?` with its `cuda` feature and a compatible NVIDIA driver/toolkit. These are not Workbench feature flags. In Lab use a registered manifest that enables the dependency feature for that configuration; a one-off `cargo run --features ...` does not change what is configured in the registered manifest.

The tensor, its device and any live allocation are owned by Candle/Rust inside the worker. Explicit scalar readback in the consuming cell follows Candle’s own synchronization and CPU/GPU transfer semantics. Workbench neither transports the storage across processes nor substitutes CPU for a GPU request. No GPU feature-build or hardware claim is implied by a CPU smoke; see [verification](VERIFICATION.md).

Run only notebooks and Cargo packages you trust. Native Rust modules and build scripts run with your account’s privileges; separating the child process does not sandbox them. See [security](../SECURITY.md).

For types defined directly in a normal notebook cell, see [inline declarations](inline-declaration-design.md). Publishing a new declaration revision does not restart the worker or implicitly rerun any producers.

[Compatibility note for earlier Candle links](resident-tensors.md) · [Native performance report](benchmark.md).
