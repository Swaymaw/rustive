# v0.5 design

## Local Rust server, two registries

The browser opens a single loopback service. The Rust binary embeds all four UI assets and the default `theme.json`; no dynamic frontend packages are fetched. A dedicated state directory holds `registry.json` and `theme.json`. Notebook files, notebook/folder grants, and Cargo kernels are independent. An explicitly registered file does **not** grant access to its parent; a folder grant permits browsing that tree and file management there. Filesystem paths are canonicalized at registration, while the browser uses prefixed IDs and relative segments. Hidden entries, traversal and symlink hops are not browsed. The loopback server checks request host, origin and a random session token, and all executable content is selected explicitly by the local user.

A kernel descriptor points to a package manifest, not a copy of the project. Cargo metadata resolves normal dependencies, path aliases, selected package library, inherited edition and default features. Lab generates per-session worker manifests outside user projects and shares a scratch Cargo target per kernel. Changing kernels never shares computed values across them. The notebook may be unrelated to the kernel's filesystem location. As in v0.4 the generation is a **projection** of that build context, not a bit-identical Cargo build: virtual workspace roots, git/private-registry projections, workspace patches, custom targets or non-default feature combinations need additional support. Explicitly registered Cargo projects may run build scripts and read data outside a registered folder; path scoping is browser navigation, not execution confinement.

## Editing, deletion and formatting

The real Rust source stays authoritative, with comment-delimited cell wrappers generated in scratch. Editable spans come from the Rust parser, using UTF-16 coordinates for JavaScript. The displayed Rust text is syntax-highlighted with a small HTML-free lexer and the editor uses a matching textarea overlay. It handles Rust comments (including nested block comments), common literal forms, identifiers/keywords, numbers and macro tokens, but it is not a full compiler lexer or language server.

Edits use a revision check and replace files atomically in the same directory. `rustfmt` is invoked directly, without a shell; a draft cell is wrapped for formatting and returned as preview, while whole-file formatting is an explicit save action. When a file begins with CRLF, the writer preserves its uniform newline convention during edits. Cell add/delete updates the actual delimiter source. File creation uses an exclusive open. File rename refuses a destination that already exists; regular files use a no-overwrite hard-link move on the same filesystem. Directories use the OS rename after an existence check (external concurrent filesystem operations aren't locked). Trash moves an entry into a hidden folder in its registered workspace and records its old location. Restore refuses to overwrite a replacement. Folder grants are needed for these operations. Removing a registered path from settings never deletes its files.

Plain text/Markdown editing is a first-party optional capability (`--text-edit`) rather than an extra package. Preview and editor rendering use text nodes rather than raw HTML. Both retain optimistic revision checking. Text preview/editing is limited to 128 KiB; Rust notebook source to 1 MiB.

## Theme and cache

Theme fields are strictly bounded or allowlisted (e.g. hex colors and named font families) before any stylesheet variables are generated. Invalid theme JSON does not replace the last saved file. Theme defaults are embedded, and the browser saves only the user's override file in the state directory.

The Rust cell engine still infers dependencies, compiles the untouched source, then compiles workers that exchange owned JSON values. Stale outputs are display-only, not runtime inputs. When cell boundaries or shared source change, invalidation is conservative. No long-lived Rust object graph, background filesystem watcher, or network access is implied.
