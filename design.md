# v0.7 design notes

## Source and execution

Use one comment-cell engine for browser and CLI. Rust cells remain ordinary statements inside main. Markdown needs to be commented-out Rust, but does not need a block wrapper. New edits use one line comment per Markdown line, plus a narrow `//|` escape if a line would look like a delimiter. A compatibility reader for older Markdown blocks is intentionally retained. The formatter masks Markdown bodies and restores them afterwards to preserve prose and fences.

The process works in the notebook directory for runtime I/O. For file-backed top-level module declarations, generated snapshots rebase module paths to the real sibling files; the source is not rewritten. Modules within the notebook directory are fingerprinted to invalidate affected session outputs. Broad macro-driven module layouts, compile-time includes opened relative to generated wrappers, and arbitrary Cargo scripts are not transparently projected. Use the chosen Cargo package where possible.

## Interface

The UI takes cues from the [Colab notebook overview](https://colab.research.google.com/notebooks/basic_features_overview.ipynb): distinct text/code surfaces, a lightweight cell command rail, and an uncluttered outline rather than showing every action as a large box. CSS variables back color and spacing settings. Menus share a single outside-pointer / Escape / mutual-exclusion handler; they do not install per-row document listeners.

Host-native Delete is intentionally reversible when supported. No fallback permanently unlinks items after Trash fails. Legacy Lab Trash is still visible so previous files can be recovered. Copy Path resolves the currently registered file at the server, and falls back to an explicit copy dialog when Clipboard API permission is limited.

## Extensions and release packaging

Use a manifest/version boundary instead of package-specific UI code. Copilot is one built-in manifest, off by default. Provider input is limited to the reviewed excerpt and question; enabling a setting does not authorize sending. The browser never receives arbitrary extension JavaScript and cannot ask the backend to run an arbitrary command. The local trusted command boundary is not a sandbox.

All server assets are embedded at compile time. A Cargo installation supplies a single executable, with separate persistent settings and private scratch workers. The source handoff includes CI, issue templates, contribution and security guidance. No package is published, no external upload is performed by the app without a user action, and the source's public license is left to the rights holder.
