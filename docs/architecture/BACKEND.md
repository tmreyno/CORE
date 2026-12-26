# Rust desktop backend

Start at [lib.rs](../../src-tauri/src/lib.rs) for the public Rust interface and
[commands](COMMANDS.md) for the IPC inventory. The Cargo package is
`core-ffx`. The library name used by Rust callers is `ffx_check_lib`.

## Navigation

Paths below are relative to [src-tauri/src](../../src-tauri/src).

| Task | Implementation |
| --- | --- |
| Start the executable | `main.rs` dispatches evidence CLI requests before desktop logging and `run()` |
| Handle evidence CLI requests | `report/integrity.rs`, `commands/project_db/artifacts/timeline.rs` and the recovery module in `ffx-ewf` |
| Examine artifacts, email and scanned PDFs | `search/forensic.rs`, `search/mail_store.rs`, `search/ocr.rs` and `search/page_search.rs` |
| Add a plugin or native menu | `app/mod.rs` and `app/menu.rs` |
| Change setup, window cleanup or macOS reopen | `app/bootstrap.rs` |
| Register a desktop command | `app/full.rs` and, if shared, `app/acquire.rs` |
| Accept IPC arguments and emit progress | `commands/` and the corresponding handler module |
| Change byte-source hashing, job state or drive classification | `services/hashing/{source,batch,ewf,queue,scheduling}.rs` |
| Change verified copy, report or cancellation behavior | `services/export/` |
| Inspect pending images, manifests or read-back verification | `services/acquisition/{verify,manifest,image}.rs` |
| Read executable, EXIF, registry or SQLite artifacts | `adapters/artifacts/`, exposed as `artifact_readers` in both editions |
| Resolve nested archive paths and byte ranges | `adapters/archive/nested.rs` |
| Change logging or application directories | `infrastructure/{logging,app_paths}.rs` |
| Define a project model or merge projects | `project/` |
| Load, save or migrate .cffx JSON | `storage/project_file/` |
| Open, switch, copy or close a case database | `storage/sessions/` and `commands/project_db/mod.rs` |
| Queue a window operation or reserve a project | `storage/sessions/ownership.rs` and `storage/sessions/save_as.rs` |
| Inspect E01 and AD1 segments | `commands/segment_inventory.rs` |
| Recover bookmarks, tags and notes after a failed save | `storage/project_db/bookmarks.rs` and `commands/project_db/bookmarks.rs` |
| Reconcile interrupted publication | `report/publication.rs`, `search/export_history.rs` and `commands/vfs/export_audit.rs` |
| Trace a verified NTFS export receipt | `commands/vfs/export_audit.rs` |
| Read large evidence sources for search | `search/range_reader.rs`, `search/documents.rs`, `search/forensic/stream.rs` and `search/ocr/provider.rs` |
| Work with .ffxdb schema, migrations or SQL | `storage/project_db/` |
| Change the global database or project backups | `storage/database.rs` or `storage/project_recovery.rs` |
| Work on a review feature | `search/`, `report/`, `processed/`, `dedup/` or `viewer/` |

The root module re-exports the desktop format adapters, runtime helpers,
menu and databases. Existing Rust imports such as `crate::archive` and
`ffx_check_lib::project_db::ProjectDatabase` still identify one implementation.
The document viewer re-exports the shared artifact readers so existing
review callers retain their original module paths.
The [forensic library guide](FORENSIC_LIBRARIES.md) maps each format to its crate.

## Application lifetime

The default Cargo feature `full` includes `flavor-review`. The `review` feature
also selects the full handler list. The `acquire` feature with defaults
disabled selects the smaller registration list. The separate CORE-ACQ project
owns standalone Acquire releases. See [the acquisition boundary](../ACQUIRE_BOUNDARY.md).

Both lists install the same plugin chain, native menus, event handlers and
deferred initialization. The first call to `portable::get_config()` resolves the storage location.
Logging, IPC requests and deferred setup share the result via `OnceLock`.
This keeps early database requests and audit logs on the correct volume. The application registers both the UFED archive bridge and the
archive UFED detector. Window destruction stops the window's hash job, drops
its review index when enabled, and closes its project database. The final
project closure releases shared image readers.

## Following an operation

For `hash_source`, the command validates and normalizes the algorithm before
offloading work. The service resolves the source, reads its bytes and sends
progress to a callback. The command emits `hash-source-progress` on its app
handle. For `export_files`, the command passes a callback that emits
`copy-progress` only to the invoking window. VFS and disk exports share a
cancellation registry. Keep receiver, payload keys and event names stable.

The project database map is keyed by window label. Queued database work
captures the database instance with `ProjectOwner` so a late result cannot
write to another case opened under the same label. `OpeningWindow` tracks
pending opens and a file lock coordinates access between processes.
[Isolation tests](../../src-tauri/src/commands/project_db/isolation_tests.rs)
exercise aliases, delayed operations, competing processes and crash recovery.

When opening a case, `storage/sessions/mod.rs` validates the expected
manifest state. The database checks its stored project ID. Recover pending
publications before making the new session available to writers.

Save As holds the same lock as writers while copying the source database, so the snapshot includes committed
WAL records. A failed destination save must leave the original case open.
See the [case model](../CASE_DATA_MODEL.md).

## Validation

Run from the workspace root with the native prerequisites installed.

```sh
node scripts/validation/check-commands.mjs
cargo test --locked -p core-ffx --lib -- --test-threads=1
cargo test --locked -p core-ffx --test project_compatibility
cargo test --locked -p core-ffx --test portable_startup
cargo test --locked -p core-ffx --test ewf_roundtrip
cargo check --locked -p core-ffx --no-default-features --features review
cargo check --locked -p core-ffx --no-default-features --features acquire
```

For a focused pass, filter the library suite by `storage::sessions`,
`services::`, or `adapters::archive::nested`. Verify the number and names
of tests that actually ran. Rust test identifiers follow module paths.
