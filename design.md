# v0.6 design decisions

## The notebook is the Rust file

Structural changes splice complete parser-derived cell ranges. If an implicit preamble moves, Lab gives it an explicit delimiter so it stays a separate cell. Moving does not silently fix source dependencies; rustc remains authoritative. An invalid move can be undone without rerunning. A Markdown cell has a reserved `[md]` label and one `/* rnb:markdown` comment, with no Rust statements. Escape literal `~` as `~~` and literal open/close comment delimiters as `~o` / `~c`. These rules keep arbitrary Markdown, including fenced Rust examples, from escaping the host comment or creating a false cell boundary. In the browser Markdown and output are rendered through text nodes, not raw HTML.

## Run All and undo are separate operations

Normal Run uses the dependency graph and keeps unrelated/prior valid results. Run All validates/builds once per source version, invalidates prior Rust results, then executes every Rust cell exactly once in visible order. It stops on failure. Markdown does not run. Undo records **source snapshots**, not runtime effects: it restores one saved action at a time across the same file, verifies the last rewritten revision, and will not overwrite an intervening external change. Native textarea undo still applies to unsaved text. Undo history is bounded (64 actions / 24 MiB total), session-only, and does not try to reverse Rust side effects; use Trash Restore for moved filesystem entries.

## Local picker and independent kernels

The browser cannot obtain an absolute OS path from a normal file input because the File API deliberately exposes only a file name. The local server therefore provides a names-only navigator for paths on **the host running Lab**, starting at Home with Launch folder and Up shortcuts. Navigation does not grant access; selecting a folder or file does. Hidden/build folders and symlinks are not shown, and each listing is bounded. Normal file operations remain scoped to explicitly registered paths. See [MDN's File.name documentation](https://developer.mozilla.org/en-US/docs/Web/API/File/name).

Startup discovery scans registered folders for package Cargo manifests, skipping symlinks, hidden/build dirs and virtual roots. It stops after bounded work; users can rescan or pick a manifest directly. Listing a manifest never builds it. Kernel generation still projects a local Cargo build using the selected package's normal dependency graph and defaults. Git/private-registry dependencies, workspace patches, arbitrary feature selection and cross builds remain outside this projection. Run only code you trust: the notebook and Cargo build scripts execute with local account privileges. The server is loopback-only.

## Editing surfaces

The Rust editor keeps a native textarea as the source of truth with a synchronized token overlay. It adds indentation shortcuts without replacing native undo. Markdown gets a similar overlay, insertion controls and a live preview. Text editing uses UTF-8/content checks rather than extensions; a read-only switch is available. Save performs optimistic whole-file revision checks, including after formatting. Before a whole-notebook rustfmt run, Lab masks Markdown bodies with temporary comment placeholders, then restores each payload byte-for-byte so rustfmt cannot introduce Markdown indentation. The UI exposes structural controls on hover **and focus**, and keeps them visible on touch-only layouts.
