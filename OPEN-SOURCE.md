# Open-source release checklist

## Included

- Apache-2.0 license text, Cargo license metadata, and a project notice.
- Locked Cargo and browser test dependency graphs, contributors’ quick start, security policy, issue/PR templates, and a Linux/macOS/Windows GitHub Actions test matrix.
- Dependency license inventory from locked Cargo metadata and the browser test lockfile. Development tooling and the GitHub Copilot CLI are not bundled in the source handoff.
- Source install and embedded browser assets, plus editable SVG architecture documentation. The bundled Candle demo is source only and has its own dependencies. Review the actual target and dependency notices before redistributing a binary. No generated build outputs, application state, account tokens or runtime captures belong in the release archive.

## Before publishing

1. Run hosted CI on the intended repository and confirm Windows Recycle Bin/macOS Finder Trash behavior. Set a repository URL in Cargo metadata, a private vulnerability reporting route if available, and a release tag.
2. Run a current RustSec audit and an npm audit for the optional test tooling. Investigate findings; a license inventory is not a vulnerability scan.
3. For any prebuilt binary, generate and include upstream notices/license texts for that exact target and build. Follow the notices and redistribution terms of all third-party components. The source bundle includes references; it does not vendor dependency source.
4. Check names again before distributing in a new registry. Keep `publish = false` until the owner chooses to publish. Publishing to GitHub or crates.io is not part of this handoff.

Use [VERIFICATION.md](VERIFICATION.md) for what was actually exercised.
