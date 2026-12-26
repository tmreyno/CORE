# CORE integration and acceptance checks

The [previous integration](DEVELOPMENT.md) ended at `f7bb350e`.
The local checkpoint `5f186fc6` preserves the original layout at `43f07e21`
with all 149 development files. Since the previous comparison, 51 more
paths had changes and 22 previously captured files changed again.
The two layouts used the same shared libraries at `4f2a09c2`.

## Regression results on Apple silicon

| Automated check | Original layout | Reorganized layout |
| --- | ---: | ---: |
| Frontend tests passed | 3,679 | 3,700 |
| Frontend files passed | 284 | 290 |
| Rust workspace tests passed | 3,453 | 3,459 |
| Rust tests ignored by default | 8 | 8 |
| Full / acquisition command registrations | 420 / 237 | 420 / 237 |
| Literal frontend command names | 365 | 365 |

The ordered registrations match for both editions. The
[command inventory](../architecture/COMMANDS.md) was generated independently
from each layout. Rust signatures and observed top-level argument keys match.
The comparison of literal frontend titles and Rust test name endings,
including duplicates and ignored status, found no missing entries.
The [six existing exceptions](../architecture/COMMANDS.md#existing-exceptions)
remain separate compatibility questions.

## What the case checks exercised

- A [native test](../../src-tauri/src/commands/project_db/isolation_tests.rs)
  opens a copy of the [v2 manifest](../../tests/fixtures/projects/review-v2.cffx).
  After Save As it rejects a stale write, reopens the copy, checks a saved
  query and viewer selection, and reads both audit histories through separate
  SQLite connections. It compares the original manifest byte for byte.
- [Frontend recovery tests](../../src/features/projects/state/__tests__/annotationLifecycle.test.ts)
  use the same fixture and simulate native replies. They exposed a missed
  edit flag when a save failed during an edit. A failed or rejected save
  now leaves concurrent edits marked as unsaved only for the original
  owner. Tests also cover recovering a tagged note and its selection,
  preserving a bookmark deletion and leaving a replacement session alone.
- [Integrity review](../../src/features/integrity/components/IntegrityWorkspace.test.tsx)
  covers stale completions, replaced segments, bookmark destinations and
  the distinction between live results and restored history.
- The disk exhaustion and read-only device tests passed separately using
  disposable volumes. The remaining ignored tests are subprocess workers
  exercised by their parent tests for crash recovery and interrupted
  publication of manifests, reports, search results and NTFS exports.

## Build and packaging

TypeScript, import checks, production web bundling, WebKit, Rust formatting,
workspace checks, Clippy and the reduced acquisition and review builds passed.
The unsigned debug bundle embeds the production web assets. It passed
portable and installed-mode startup checks in isolated homes and all 163
synthetic report integrity checks. The native build used the host CPU,
disabled optimization and debug information for the core-ffx development
profile and used the LLVM linker for tauri-macros.

The [regression matrix](REGRESSION_MATRIX.md) gives commands and manual
release checks. These tests used disposable data. They do not establish
examiner acceptance on real case copies, Windows or Linux behavior,
release signing or updater compatibility.
