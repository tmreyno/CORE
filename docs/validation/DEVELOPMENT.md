# Development integration checks

The [previous comparison](INTEGRATION.md) covers the initial integration
through `60149cff`. Merge `d3ac5e37` brings in the committed application
at `43f07e21`. The next comparison adds the 98 local files captured from that
checkout on December 26, 2026. This includes the narrow PDF layout, its
regression test, the macOS Window menu ID, updated search documentation
and the singular match count in the search export history.

Both sides used core-shared `4f2a09c2` on Apple silicon. The final native
run includes the Window menu registration and edition-specific compilation
guards. The original Rust baseline predates the menu identifier change.

## Comparison

| Check | Original layout | Feature layout |
| --- | ---: | ---: |
| Vitest on committed source | 3,598 | 3,612 |
| Vitest with development changes | 3,644 | 3,660 |
| Rust workspace with development changes | 3,428 | 3,433 |
| Rust tests ignored by default with development changes | 4 | 4 |
| Full / acquisition handlers | 418 / 235 | 418 / 235 |
| Frontend literal command names | 363 | 363 |

The committed merge also passed 3,404 Rust tests with 3 ignored.
Counts exclude ignored tests. Comparing literal frontend test titles and
the final segments of Rust test names, including repeat counts, found no
missing tests in the development comparison.

One run of the original layout hit the [known viewer timeout](BASELINE.md)
while importing the binary viewer for a `.SYS` entry. The individual test
and a full rerun of the same source passed. The reorganized test waits
for the request and still checks its payload and the absence of extraction.

The original and reorganized applications have identical ordered handler
lists for both editions. The [command inventory](../architecture/COMMANDS.md)
from the local snapshot includes intentional changes to 17 command records
relative to the committed application. The adapted calls match that snapshot.

## Regression coverage

- [Project isolation](../../src-tauri/src/commands/project_db/isolation_tests.rs)
  covers aliasing, window destruction, queued requests, a process crash and
  recovery. [Case switching](../../src/features/projects/state/__tests__/caseIsolation.test.ts)
  and [indexing](../../src/features/search/hooks/__tests__/useSearchIsolation.test.ts)
  exercise the corresponding UI behavior.
- [Menu listener tests](../../src/app/hooks/__tests__/useMenuActionsRuntime.test.ts)
  include disposal before registration finishes. The hook now removes a
  late listener and ignores events queued after disposal.
- Native tests cover read-only search, source access and OCR.
  [PDF tests](../../src/features/viewers/components/pdf) exercise range
  reads, navigation, cancellation and thumbnail cleanup.
- TypeScript, the import and command checks, Vite production bundling and
  WebKit navigation passed. Cargo formatting, workspace checking, Clippy
  and both reduced edition checks passed. The custody amendment handler
  keeps the existing Tauri argument names with a local exception to Clippy's
  argument-count limit.
- The [storage checks](../../.github/scripts/storage-tests.sh) ran separately
  with disposable images for disk exhaustion and read-only device readback.
  The two ignored crash workers are exercised by their parent tests.
- The [native startup check](../../tests/end-to-end/native-macos.py) passed
  twice per mode with fresh homes, including database location, schema and
  integrity. The bundled binary passed all 163 synthetic report checks
  covering tampering, attribution, interrupted publication and recovery.

## Scope

See the [regression matrix](REGRESSION_MATRIX.md) for reproduction and
manual release checks. The local build used native CPU flags, optimization
and debug information at zero for the core-ffx development profile, and
the bundled LLVM linker for tauri-macros. The app is an unsigned macOS
debug bundle with production web assets. Signing, updates, other platforms
and examiner acceptance on representative case copies remain release checks.
