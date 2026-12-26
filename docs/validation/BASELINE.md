# CORE reorganization baseline

The comparison starts from clean CORE commit
`217ee3a5a10a175dc25d8e97bb3f882ef6da33da` and sibling core-shared
`4f2a09c2e167ba79a37e8097ee6c64c4ae0c31f0`. Both runs used macOS on
Apple silicon, Node 25.1 and Rust 1.92. The reference excludes parallel,
uncommitted work. The [regression matrix](REGRESSION_MATRIX.md) lists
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
documents inherited unmatched names. Equality to that inventory is a
compatibility check, not a guarantee that every caller works.

The WebKit check creates a browser-mode project in a non-persistent store,
cycles through Browse, Examine, Findings, Report and Browse, and opens Help.
It does not exercise Tauri file dialogs or native device operations.
The main JS chunk grew by 8.30 kB compressed. Repeat timings on dedicated
hardware before drawing performance conclusions.

## Native checks

The reference workspace formatting check found two long assertions in
`crates/ffx-common/src/artifacts.rs`. The formatting change only wraps these two assertions. The reference and reorganized Rust suites use a locked workspace
and a single test thread per executable. The saved-case compatibility test
uses the same synthetic file in Rust and TypeScript.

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
