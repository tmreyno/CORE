# CORE reorganization baseline

The reference application source is CORE commit
`217ee3a5a10a175dc25d8e97bb3f882ef6da33da` and sibling core-shared
`4f2a09c2e167ba79a37e8097ee6c64c4ae0c31f0`. Both runs used macOS on
Apple silicon, Node 25.1 and Rust 1.92. The reference excludes parallel,
uncommitted work. The Rust comparison includes the new saved-case test
on both sides, so it checks the original loader and its replacement. The [regression matrix](REGRESSION_MATRIX.md) lists
the commands, required fixtures and release checks.

## Frontend and desktop interface

| Check | Original | Reorganized |
| --- | --- | --- |
| TypeScript with no emit | Passed | Passed |
| Vitest, 3 thread workers | 3,457 passed, 1 failed in 263 files | 3,471 passed in 268 files |
| Vite production build | 59 JS chunks | 59 JS chunks |
| Main JS chunk, raw / gzip | 1,413.96 / 375.23 kB | 1,437.77 / 383.53 kB |
| WebKit production navigation | Passed | Passed |
| Full / acquisition handlers | 408 / 234 | 408 / 234 |
| Literal frontend command names | 351 | 351 |
| Literal lazy imports | 47 | 47 |

The original uppercase `.SYS` viewer test timed out before the lazy viewer
issued its request. It reproduced in isolation. The test now waits for the
request with a bounded timeout and checks the same payload and absence of
extraction. The production viewer routing and test expectations are unchanged.

The reorganized suite includes the original 263 files and 13 additional
Vitest cases. Seven separate Node tests exercise the checkers. The import
check resolves 170 local mock references. It reports no missing targets or
static import cycles. The [command inventory](../architecture/COMMANDS.md)
documents inherited unmatched names. The comparison catches changes to that inventory.
Runtime behavior still requires tests.

The WebKit check creates a browser-mode project in a non-persistent store,
cycles through Browse, Examine, Findings, Report and Browse, and opens Help.
It does not exercise Tauri file dialogs or native device operations.
The main JS chunk grew by 8.30 kB compressed. Repeat timings on dedicated
hardware before drawing performance conclusions.

## Native checks

| Check | Original | Reorganized |
| --- | --- | --- |
| Desktop library | 1,835 passed, 3 ignored | 1,838 passed, 3 ignored |
| Entire Rust workspace including integrations and docs | 3,292 passed, 3 ignored | 3,296 passed, 3 ignored |
| Shared v2 project and native E01 round trips | Both passed | Both passed |
| Workspace formatting | Two long assertions | Passed |
| Acquisition without default features | 58 compile errors | Passed including test targets |
| Review without default features | No baseline recorded | Passed including test targets |
| Full workspace check and Clippy for all targets | No baseline recorded | Passed |
| Strict Clippy for the desktop package, all targets and features | No baseline recorded | Passed |

The original run completed 37 suites and the final run completed 38.
Comparing the final segment of each
test name and its ignored status, accounting for repeats and module moves,
found no removals. Three new library tests cover window isolation after saving
and reopening an older case, source hashing and verified export, and
ordered raw image readback with cancellation. A fourth test covers early
portable-path selection in an isolated executable. Formatting in
`crates/ffx-common/src/artifacts.rs` changed only two test assertions.

The [storage tests](../../.github/scripts/storage-tests.sh) separately
passed both disk exhaustion on a temporary 32 MiB volume and readback
of a read-only 16 MiB disk image against the backing file's SHA-256.
The script detached both images. The third ignored test is a helper
invoked as a child process by the passing crash-recovery test.

The acquisition-only Rust configuration on the original tree and the first
migration draft both failed with the same 58 compile errors at the same
source locations. Four artifact extractors used dependencies restricted
to the review configuration. The fix makes binary, EXIF, registry and
SQLite readers shared while leaving document rendering and review commands
gated. It uses the versions already in the lockfile.

To reproduce the local workspace comparison with reduced code generation
for the desktop package, use the following command for each tree. These
options do not change repository profiles or the list of enabled features.

```sh
cargo test --locked --workspace --no-fail-fast \
  --config 'profile.dev.package.core-ffx.opt-level=0' \
  --config 'profile.dev.package.core-ffx.debug=0' \
  -- --test-threads=1
```

## Desktop verification and limits

The first launch of the unsigned macOS debug bundle passed. A repeat
launch exposed a race. An IPC request opened the installed database in the
temporary home folder before deferred setup finished detecting the portable
marker. The original startup sequence queried the database and the audit log
through a configuration that could still be unset. The first path request now
resolves the configuration once. Other callers wait for the same decision.
This can move removable-volume detection earlier in startup.

The [first-lookup regression test](../../src-tauri/tests/portable_startup.rs)
starts a fresh test process with its own marker. It asks for database and
audit paths before deferred setup and verifies that the paths survive setup.

The final unsigned debug app used the production Vite assets with the
Tauri custom protocol. Updater artifact generation and signing were disabled.
The [native startup check](../../tests/end-to-end/native-macos.py) passed
four launches with a marker and four without. Every run used a fresh home,
checked that the other database location remained empty, and verified the
expected schema and SQLite integrity. The separate WebKit check passed on
the same frontend assets.

These local results cover Apple silicon. They do not cover signed updates,
Windows and Linux packaging, a full manual review of the desktop UI or
representative examiner cases. Use the [release checks](REGRESSION_MATRIX.md)
for those environments. No case schema version or lockfile changed.
