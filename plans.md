# What to build next

## Native Rust sessions

- Run actual verification on Mac, Windows, Metal and CUDA configurations. Verify explicit device selection, crash/restart recovery, and warm consumer edits without a producer rerun. Separate compile, load, dispatch, device work, and preview/readback timing.
- Broaden Rust lifetime, closure, and move coverage using compiler-checked examples instead of hidden cloning or replay. Define which cross-cell mutations invalidate downstream exports.
- Measure long-session memory use and provide clear reset/reclamation controls; loaded cell modules must remain available while older values still depend on them.
- Keep the dynamic entry private. If multiple processes eventually share GPU storage, design a separate backend-specific transport; a Rust binding or native pointer is not a transferable GPU handle.

## General Lab priorities

1. **Make cross-cell writes unambiguous.** Track supported writes as new binding versions, or reject unsupported writes instead of reading old state. Acceptance: `let mut score = 1_i32;`, separate `score += 2;`, then print `score=3`, even with an unrelated broken fourth cell. A required invalid update should point to the update cell. Until then use `let score = score + 2;`. Retain cached expensive work whenever inputs did not change.
2. **Finish the extension lifecycle before growing the catalog.** Verify official Copilot setup and sign-out on real authorized accounts and host platforms. Add generic disconnect/removal, version migration and rollback, actionable authentication errors, and a developer conformance fixture. Keep setup opt-in, manifest-owned, and independent of notebook source. Longer term, consider stronger process isolation and previewable source edits.
3. **Reduce cold execution time.** Compare first run, repeated run, edited-cell run, and Run All under identical cache and kernel conditions. Measure compile, execution, and peak memory separately. The [v0.6 measurements](benchmark.md) are historical, not v0.10 performance data.
4. **Keep the editor small until usage demands more.** Add configurable bindings and a command palette if shortcuts clash. Prioritize scoped find/replace over multi-cursor editing. Only persist history across restarts with opt-in retention and an explicit clear command, since history can contain old source or secrets.
5. **Harden contributor and release workflows.** Run hosted OS CI and real Finder/Recycle Bin tests; review target-specific binary notices and signing, the dependency audit, and registry names before publishing. Keep source releases and publishing separate.
