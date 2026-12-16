# v0.4 design

## The workspace and the notebook

Lab is a separate entry point from the v0.3 single-file browser. One launch selects a workspace directory. The file tree loads folders on demand; text files and manifests open as previews, while Rust files get notebook tabs. Lab never launches a kernel just by expanding a folder. An ordinary program remains one `.rs` source file: `// %%` partitions statements inside `main`; no generated wrapper is written back into the source.

There are only two recurring controls: **Kernel** next to the workspace header, and **Run** on each cell. Clicking a cell's code opens a textarea in place. **Save** writes that cell's exact span back to its source file, with a whole-file revision check; **Ctrl/⌘+Enter** saves and runs. Parse failures have a whole-source repair view so that a typo that breaks the cell layout isn't a dead end. The file tree and editor use neutral tones. Rich stdout is text-only Markdown; diagnostics and stderr are separate. Cached values are retained behind a disclosure rather than taking up the default workspace.

## Registry and kernel generation

A **kernel** is a reproducible local build recipe, not a permanently running Rust process.

| Component | Responsibility |
|---|---|
| Workspace | Bounds navigation and editing to the chosen directory, hides internal directories, and refuses symlink traversal. |
| Registry | Discovers package manifests. IDs are stable hashes of manifest-relative paths, so equal package names in different directories do not collide. Virtual workspaces supply members but are not compilable kernels. Standalone Rust is always registered. |
| Recipe | Gets package edition, direct normal dependencies and workspace-inherited configuration from Cargo metadata. Projects their names, features, aliases, defaults and target clauses into a scratch package. Exposes the selected package's library under its crate name. An existing workspace lockfile is copied as a seed, never written back. |
| Generation | Tied to manifest/dependency shape, selected lockfile, toolchain override and local Cargo-source stamps. A changed generation gets a fresh runtime/cache. Local dependency builds share a scratch target directory per kernel; notebook binaries are uniquely named, so two notebooks cannot replace each other's worker. |
| Notebook session | Keyed by file and kernel. First type-checks the complete saved Rust source with the chosen kernel. Then compiles the generated cell wrappers under that same recipe. The existing dependency planner only executes uncached prerequisites and the selected cell. |

The scratch project declares a small internal transport crate instead of adding a second user-visible serde alias. The worker retains owned, JSON-compatible exports in a temporary cache, using the producer's inferred Rust return type at the input boundary. The common dependencies compile once per target cache where Cargo can reuse them. Changing a Rust cell recompiles its worker but does not itself replay cached computations.

## What the asterisk means

A result without an asterisk completed successfully against the active source/dependencies/kernel generation known to Lab. A draft marks the edited cell and its dependent results with `*`. After save, stale results remain readable but are **never inputs** to another cell. A successful rerun replaces the display and clears its marker; a compile or runtime failure does not. Switching kernels can show the previous output as a stale preview until the new kernel runs. The old cache stays scoped to its own selected kernel.

Asterisk status is checked on interactions, not by continuously watching all project files. Lab records Rust and Cargo sources of discovered local packages; external data is intentionally outside the DAG. Rerun its loading cell explicitly. That single action replaces a permanent Invalidate control.

## Boundaries

The HTTP listener binds to loopback and requires the same host, origin and a session token for actions. It is not a sandbox. Rust programs and trusted Cargo build scripts run as the local account. Kernels build offline on demand; no builds are sent to a remote service. For unsupported Cargo behavior and constraints see [different.md](different.md).

Background reference: [Cargo metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html), [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), and [Cargo dependency options](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html).
