# Changelog

## 0.9.0

- Add per-cell redo for unsaved input and saved history, with VS Code-style line editing keys.
- Let extensions declare installation and sign-in; Workbench hosts a common setup dialog.
- Add in-app installation and GitHub device sign-in for the bundled Copilot extension.
- Document cross-cell mutation limitations and next maintenance priorities.

## 0.8.0

- Run a selected Rust cell without compiling unrelated cells; display diagnostics below the cell that caused them.
- Shift-click Run to insert below after success; Shift+Enter advances, adding a cell at the end.
- Keep independent cell undo across saves, runs, switching cells and reordering during a Lab session.
- Open a new-file name prompt from the keyboard or Files toolbar.
- Provide the selected Rust draft and optional direct dependency source to reviewed Copilot prompts.
- Adopt Apache-2.0 and update the JSON dependency in the application and workers.
