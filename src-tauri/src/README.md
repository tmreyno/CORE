# CORE-FFX Rust backend

The [backend map](../../docs/architecture/BACKEND.md) describes ownership,
the lifetime of a window, service boundaries and storage. The executable
is in [main.rs](main.rs). [lib.rs](lib.rs) selects the edition and
preserves the public library name and module paths used by integrations.

## Adding a command

1. Keep format logic in the [workspace crates](../../docs/architecture/FORENSIC_LIBRARIES.md).
   Put desktop orchestration in a matching service. Keep project files,
   SQLite sessions and recovery in [storage](storage).
2. Accept arguments and resolve the invoking window in [commands](commands).
   Forward progress only to the original recipients. Preserve cancellation
   semantics and return errors to the caller.
3. Register the command in [full.rs](app/full.rs) and, for shared commands,
   [acquire.rs](app/acquire.rs). Builder plugins live in [app/mod.rs](app/mod.rs).
4. Update the matching [frontend API](../../docs/architecture/FRONTEND.md)
   and [command contract](../../docs/architecture/COMMANDS.md).
   Check the emitted event names and the payload from both ends.

## Following existing features

| Area | Entry points |
| --- | --- |
| Container routing and format detection | [Container adapters](adapters/containers), [formats](adapters/formats.rs) |
| Evidence verification and export | [Hashing](services/hashing), [acquisition](services/acquisition), [verified copy](services/export) |
| Load or save a case | [Project types](project), [JSON persistence](storage/project_file), [window sessions](storage/sessions), [SQLite](storage/project_db) |
| Review | [Search](search), [processed databases](processed), [deduplication](dedup) |
| Universal, document and database viewers | [Viewer commands](viewer/document/commands.rs), [format detection](viewer/document/universal), [shared readers](adapters/artifacts) |
| Reports | [Report generation](report), including PDF, DOCX, HTML and Markdown |

## Checks from the workspace root

```sh
npm run check:contracts
cargo check --locked --workspace
cargo test --locked -p core-ffx --lib viewer::document::
cargo test --locked -p core-ffx --test project_compatibility
cargo test --locked -p core-ffx --test ewf_roundtrip
```

Use `ffx_check_lib` in integration tests. See the
[regression matrix](../../docs/validation/REGRESSION_MATRIX.md) for edition,
lifecycle and workspace checks. Use temporary destinations and read-only
evidence. Use the [path safety helpers](../../crates/ffx-common/src/path_security.rs)
for paths derived from untrusted input.
