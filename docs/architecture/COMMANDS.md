# Desktop command contracts

Run these checks from CORE after installing frontend dependencies.

```sh
node --test tests/contracts/check-commands.test.mjs
node scripts/validation/check-commands.mjs
```

The [inventory](../../tests/contracts/commands.json) records the development
snapshot based on `43f07e21`. The [regression record](../validation/DEVELOPMENT.md)
describes how the original and reorganized layouts were compared.
Search for the command string to see its
registered handlers, Rust declarations and unique top-level keys passed at literal
TypeScript call sites. The file intentionally omits module paths so a move does
not require changing the baseline.

| Baseline | Count |
| --- | ---: |
| Registered in `run_full` | 418 |
| Registered in `run_acquire` | 235 |
| Registered in both | 235 |
| Unique frontend literal names | 363 |
| Frontend names registered in `run_full` | 355 |

For example, `search_query` belongs to `run_full`. Its Rust function takes a
window plus search options. The frontend passes `{ options }` because Tauri
supplies the window. Search for `search_query` under `src/` and `src-tauri/src/`
to locate the current caller, registration and implementation.

## Requests that depend on the active project

- Tauri supplies the invoking window to native handlers for menu state,
  audit log reads and merging. The frontend does not send a window label.
- Indexing commands accept `progressId`. New jobs can target the same
  source as a cancelled job, so match progress events to their job.
- The report wizard passes `reportScope` through the reporting and custody
  APIs. Preserve the calls that omit this key when the caller has no scope.
  Test both argument shapes when changing a shared wrapper.

## Existing exceptions

Six literal names in the original frontend have no matching entry in either
application handler. Resolve these in separate behavior changes after confirming
which callers are reachable and what payload the current backend expects.

| Baseline area | Literal commands |
| --- | --- |
| Container and lazy-loading helpers | `container_get_summary`, `get_lazy_load_settings`, `update_lazy_load_settings` |
| EWF stored hash helper | `ewf_info` |
| Performance test runner | `mmap_hex_get_file_size`, `read_file_chunk` |

Two additional names use plugin dispatch, `plugin:opener|open_path` and
`plugin:dialog|exists`. Check those against their plugins and capabilities.
The Rust declaration for `project_create` is absent from both handler lists.

## What the check covers

The checker reads the two `tauri::generate_handler!` lists and simple
`#[command]` and `#[tauri::command]` function declarations. It collects all
declarations, including AI fallback implementations. Unsupported command
attributes or handler list syntax require an explicit checker update.

The TypeScript syntax tree supplies literal calls to `invoke`, `invokeCommand`,
`syncInvoke` and `asyncInvoke`. A question mark marks a variable payload,
spread or computed key. Dynamic command names, nested data fields, payload values,
event subscriptions and runtime feature selection need separate tests.
The checker detects changes from the baseline. It cannot establish that a
command executes successfully, that a Rust type serializes correctly, or that
the original caller is valid. Keep the feature builds and workflow tests.

## Reviewing an intentional contract change

Run the checker first to identify affected commands. Verify both build flavors,
test the affected frontend API and Rust implementation, then inspect the
candidate snapshot before replacing the checked-in file.

```sh
node scripts/validation/check-commands.mjs --print > target/commands.candidate.json
git diff --no-index tests/contracts/commands.json target/commands.candidate.json
```

Use a fresh candidate only after a successful scan. Include intentional
interface changes and corresponding tests in the same review.
