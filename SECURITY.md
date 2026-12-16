# Security model and reporting

Workbench is loopback-only, meant for a trusted interactive user. Notebooks, Cargo build scripts and trusted command extensions execute under the local account. This is not a multi-tenant execution sandbox. Do not bind Lab through a public proxy, register sensitive directories unnecessarily, or enable executable extensions you have not reviewed. Copilot prompts go to the provider only after a user reviews and sends them.

Native Rust sessions compile real project dependencies and load generated Rust modules into a dedicated local child. The child runs with your privileges; it is not a security sandbox. The generated entry uses a private in-process opaque state pointer, never a browser-facing pointer. Saving or sharing the source does not persist live values. Treat displayed values as notebook data and omit private output from bug reports.

For a suspected vulnerability, use the repository's private security reporting form once enabled. If it is unavailable, contact the maintainer privately before publishing details. Include the affected version and a synthetic reproduction. Do not include credentials, sensitive source or real notebook data.

Extension setup is opt-in code execution for a trusted extension. Review contributed manifests, provider URLs, executable hashes and setup commands before registering them. GitHub sign-in credentials belong only on GitHub's site; the Workbench dialog displays a one-time code and status, not a password or token form. Never attach real authorization codes, provider profiles, or notebook data to bug reports.
