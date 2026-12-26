# CORE regression matrix

Use a checkout with the [pinned shared dependency](../architecture/DEPENDENCIES.md)
and the platform's native prerequisites. Keep all source fixtures read-only
and use a new temporary folder for each writable case, database and export.

## Automated checks

Run from the repository root. The UI suite uses jsdom and mocked native
commands. The WebKit smoke test loads the built bundle in a non-persistent
store. It exercises browser behavior without native IPC.

```sh
npm run check:frontend
bash scripts/validation/webkit-smoke.sh  # macOS with Swift and Python 3
cargo fmt --all -- --check
cargo check --locked --workspace
cargo check --locked -p core-ffx --no-default-features --features acquire --tests
cargo check --locked -p core-ffx --no-default-features --features review --tests
cargo clippy --locked --workspace --all-targets
cargo clippy --locked -p core-ffx --all-targets --all-features -- -D warnings
cargo test --locked --workspace --no-fail-fast -- --test-threads=1
cargo build --locked -p core-ffx --bin core-ffx
python3 scripts/check_evidence_reports.py "${CARGO_TARGET_DIR:-target}/debug/core-ffx"
```

`npm run check:contracts` is the fast command inventory and import check.
Review any change to the [snapshot](../../tests/contracts/commands.json)
against both registration lists before refreshing it. The snapshot cannot
prove that a caller sent the right value or that a native library succeeded.

| Area | Automated coverage | Additional acceptance check |
| --- | --- | --- |
| Launch and shutdown | AppNavigation, app lifecycle, save and close tests, WebKit | Open two independent windows. Confirm closing a dirty case prompts once and closing the second window releases its jobs |
| Projects and recovery | [Shared v2 case](../../tests/fixtures/projects/review-v2.cffx), projectCompatibility, project_compatibility, projectLifecycle and Rust project tests | Reopen representative older projects from copies. Verify IDs, paths, selections, autosave and recovery after interruption |
| Database and audit | project database tests, write-through and Save As tests | Compare record counts, hashes, custody transfers, notes and bookmarks after saving into another directory |
| Discovery and evidence tree | Discovery, lazy loading, nested archive and viewer tests | Compare paths, entry counts and child order on the same segmented and nested fixtures |
| Image creation | Native E01 round trip, AFF4 and L01 writer tests | Reopen outputs with an independent supported reader. Check sector counts and uncompressed bytes |
| Hash and verification | Hash and EWF tests, job cancellation and case-switch tests | Check match, mismatch, missing reference and conflicting reference cases against known digests |
| Search and indexing | Search API, index hook, panel and Rust search tests | Compare ordered IDs, snippets and hit counts. Pause, resume, cancel and reopen the index |
| Examination | Artifact, mail, page navigation and recognized text tests | Open an indexed hit and verify the item, page and highlighted term. Check cancellation of recognition on macOS |
| Viewers and processed data | Viewer delegation, browser fallback and stale AXIOM response tests | Compare preview content and offsets for each supported viewer, including uppercase extensions |
| Reports and custody | Appendix, converter, persistence and report tests plus [synthetic package verification](../EVIDENCE_REPORTING.md) | Compare report fields and exported collection contents. Check PDF page breaks with long metadata |
| Export and cancellation | Verified export, archive and interruption tests | Compare extracted bytes and verify cancel leaves no successful audit event. Check source media digests and timestamps before and after |
| Editions and platforms | [CI workflow](../../.github/workflows/tests.yml), reduced Cargo builds | Run the packaged app on macOS, Windows and Linux. Check keyboard and native menus, file dialogs and updater configuration |
| Performance | [Benchmark script](../../scripts/run-hash-benchmarks.sh) | Compare the same data, storage and algorithm on the same host. Record peak memory and elapsed time |

## Case isolation and large files

Run these checks when changing session ownership, indexing, menu dispatch
or viewer loading. The native isolation suite starts child processes. Keep
those helpers behind their parent tests so they receive temporary projects.

```sh
cargo test --locked -p core-ffx --lib commands::project_db::isolation_tests -- --test-threads=1
node_modules/.bin/vitest run caseIsolation useSearchIsolation SearchIsolation useMenuActionsRuntime rangePreview PageExaminer custodyWorkflow
```

For a desktop pass, open separate disposable cases in two windows. Verify
the focused window receives menu actions. Start a search, switch cases,
then confirm delayed hits and progress stay with the original case. Check
that opening a second copy of an active project is refused. Reopen it after
closing the owner. In a narrow viewer, switch between a scanned page and
recognized text, then confirm the page and highlighted term are preserved.

## Case copies and interrupted writes

The following tests use the same [v2 case](../../tests/fixtures/projects/review-v2.cffx).
The native test copies it to temporary storage, opens its database, saves
to another folder and compares the two audit histories. The frontend test
uses an in-memory copy with simulated native responses. It checks the
edit flag, a tagged note, a deleted bookmark and an unrelated new session.

```sh
cargo test --locked -p core-ffx --lib commands::project_db::isolation_tests::review_fixture_save_as_keeps_case_history_independent -- --exact --test-threads=1
node_modules/.bin/vitest run annotationLifecycle IntegrityWorkspace wizardIntegrity SearchIsolation
```

To repeat the interruption checks, run the full native suite above. Its
parent tests set up the child processes and disposable databases. Search
the output for `interrupted_manifest_publication`, `interrupted_search_publication`,
`interrupted_report_publication` and `interrupted_export_is_conservative_and_idempotent`.
Use the [storage harness](../../.github/scripts/storage-tests.sh) for disk
exhaustion and read-only media on macOS.

## Testing a local macOS bundle

The [native startup check](../../tests/end-to-end/native-macos.py) opens
a copy of a trusted local build twice, with and without a portable marker.
Each run has a new home and temporary folder. The test checks the database
location, schema and integrity, then terminates only the test process. It needs a logged-in macOS GUI session.
Run it separately from the browser-mode navigation test.

```sh
npm run tauri build -- --debug --bundles app --no-sign \
  --config '{"bundle":{"createUpdaterArtifacts":false}}' -- --locked
python3 tests/end-to-end/native-macos.py "${CARGO_TARGET_DIR:-target}/debug/bundle/macos/CORE-FFX.app"
```

## Release evidence

Record the commit, dependency revision, toolchain, platform, fixture identifiers,
test counts, failures and skipped tests. Preserve logs separately from source
control and never include private evidence. Do not count ignored tests as passing.
The existing CI storage tests use disposable volumes and have platform-specific
requirements. The macOS and Linux storage jobs run separately from ordinary unit
tests. Signed packaging also requires the release environment.
