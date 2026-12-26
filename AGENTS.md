# Working in CORE

Read [the architecture map](ARCHITECTURE.md) and inspect the current working
tree before editing. Preserve unrelated changes. Run commands from this root.

## Where code belongs

- Keep window-wide composition in `src/app`. Create Solid signals and effects
  under the original owner, preserve initialization order and dispose listeners.
- Put a workflow and its tests in `src/features/<feature>`. Use PascalCase for
  TSX components, useName for hooks, camelCase for TypeScript helpers and
  snake_case for Rust modules. Extract a module around a responsibility.
- Keep shared UI and hooks in `src/shared`. Check the sibling core-shared
  packages before adding a second suite-wide primitive.
- Use the feature API for Tauri commands. Type payloads and results at the
  boundary. Keep lazy viewers lazy. Avoid importing an aggregate index from
  its own children.
- Keep Tauri window, event and argument handling in commands. Reusable format
  code belongs in crates. Keep project persistence separate from UI state.

## Checks before handoff

Run matching tests first, then the relevant checks in the
[regression matrix](docs/validation/REGRESSION_MATRIX.md). For an IPC change,
inspect both registration lists, compare the command snapshot, and test the
runtime behavior. Keep structural moves separate from schema, dependency or
algorithm changes. Include known-result tests for evidence processing.

Use synthetic fixtures and disposable output directories. Preserve source
evidence, existing case formats and audit history. Never test with an
examiner's live project. The npm clean:app and clean:all scripts remove
application data and do not belong in validation.
