# Integrating the evidence workflows

The [original baseline](BASELINE.md) covers the reorganization through
`6dda32bc`. The next comparison uses the committed application at `8157a240`,
including the recovery, timeline, examination and reporting changes.
The reference came from a Git archive to exclude work in progress.
Both trees used core-shared `4f2a09c2` on Apple silicon with macOS 27.0,
Node 25.1.0 and Rust 1.92.0. The lockfiles match the application revision.

## Where the changes landed

- [Examination](../../src/features/examination) owns the artifact, mail and PDF
  views, their navigation state and the native APIs. The
  [search panel](../../src/features/search/components/RecognizedPages.tsx)
  owns the recognized-page results. The AD1 navigation test checks that only
  the addressed result receives the requested focus.
- [Application composition](../../src/app) connects search, project recovery,
  shortcuts and layout. Project state and persistence remain under
  [projects](../../src/features/projects).
- [Reporting](../../src/features/reporting) handles wizard and report output.
  [Chain of custody](../../src/features/chain-of-custody) handles persistence,
  locking and amendments. A lock uses the ID of the validated record.
- [Native startup](../../src-tauri/src/main.rs) preserves the three evidence
  command-line entry points. See the [Rust map](../architecture/BACKEND.md)
  for the command registrations and storage modules.

## Comparison with the application revision

| Check | Application | Integrated |
| --- | ---: | ---: |
| Frontend tests passed | 3,541 | 3,555 |
| Frontend test files | 273 | 278 |
| Rust tests passed | 3,381 | 3,386 |
| Rust tests ignored by default | 3 | 3 |
| Full handlers | 418 | 418 |
| Acquisition handlers | 235 | 235 |
| Literal frontend command names | 362 | 362 |

A comparison of literal frontend test titles and the final segments of
Rust test names, including repeat counts and ignored status, found no
missing entries. The five additional Rust tests cover legacy project
loading, per-window state, the first portable path lookup, source hashing
with verified export, and raw acquisition readback with cancellation.

The [command inventory](../architecture/COMMANDS.md) was generated from the
reference first and compared with the integrated source. Both ordered handler
lists, the extracted Rust signatures and the literal payload keys match.
The six existing unregistered names and two plugin calls are documented there.

## Integrated checks

Workspace formatting and compilation passed. Clippy passed for all targets
and features of core-ffx with warnings denied. The acquisition and review
configurations compile with their test targets.
The EVTX fixture re-export is limited to builds with the timeline module.
Four Clippy diagnostics in the incoming code were resolved by using equivalent
standard library predicates for timestamp precision, export file extensions,
scan progress and blank report signatures.

TypeScript, seven validation tests, import and boundary checks, the Vite
production build and WebKit navigation passed. The source checks found
181 mock references and 50 lazy imports. The unsigned debug app used the
production assets through the Tauri custom protocol. Two pairs of native
launches in fresh homes passed the portable and installed database location,
schema and SQLite integrity checks.

The [report checker](../../scripts/check_evidence_reports.py) passed all
163 synthetic checks against the workspace binary and again against the
bundled executable. It covers package tampering, source attribution, interruption
and publication using small synthetic segments. EWF decoding has separate tests.

The [storage script](../../.github/scripts/storage-tests.sh) passed both
disk exhaustion on a 32 MiB volume and readback of a read-only 16 MiB image.
Both disposable images were detached. The third ignored Rust test runs as
a child of the crash recovery test.

For reproduction see the [regression matrix](REGRESSION_MATRIX.md). The
local Rust builds used native CPU flags and set the core-ffx development
profile's optimization and debug information levels to zero. The local
toolchain used the bundled LLVM linker for tauri-macros. Signed updates,
Windows and Linux packaging and manual review of representative cases
remain separate release checks.
