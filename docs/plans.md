# What to build next

## Native Rust sessions

- Run actual verification on Mac, Windows, Metal and CUDA configurations. Verify explicit device selection, crash/restart recovery, and warm consumer edits without a producer rerun. Separate compile, load, dispatch, device work, and preview/readback timing.
- Broaden Rust lifetime, closure, and move coverage using compiler-checked examples instead of hidden cloning or replay. Define which cross-cell mutations invalidate downstream exports.
- Measure long-session memory use and provide clear reset/reclamation controls; loaded cell modules must remain available while older values still depend on them.
- Keep the dynamic entry private. If multiple processes eventually share GPU storage, design a separate backend-specific transport; a Rust binding or native pointer is not a transferable GPU handle.

## General Lab priorities

1. **Show cross-cell writes in the dependency view.** Since v0.11.0 inputs are real locals that are stored back, so `let mut score = 1_i32;`, a separate `score += 2;` and a printing cell show `score=3` even with an unrelated broken fourth cell, and moves are tracked. Remaining: mark consumers stale when another cell mutates their input, and show which cell last wrote a binding.
2. **Finish the extension lifecycle before growing the catalog.** Verify official Copilot setup and sign-out on real authorized accounts and host platforms. Add generic disconnect/removal, version migration and rollback, actionable authentication errors, and a developer conformance fixture. Keep setup opt-in, manifest-owned, and independent of notebook source. Longer term, consider stronger process isolation and previewable source edits.
3. **Reduce warm compile time.** The dependency environment is now cached across sessions; most of a warm edit is now one `rustc` invocation and link per cell. Measure compile, link, execution and peak memory separately (see the [native benchmark](benchmark.md)) before trying incremental compilation or a resident compiler.
4. **Keep the editor small until usage demands more.** Add configurable bindings and a command palette if shortcuts clash. Prioritize scoped find/replace over multi-cursor editing. Only persist history across restarts with opt-in retention and an explicit clear command, since history can contain old source or secrets.
5. **Harden contributor and release workflows.** Run hosted OS CI and real Finder/Recycle Bin tests; review target-specific binary notices and signing, the dependency audit, and registry names before publishing. Keep source releases and publishing separate.
