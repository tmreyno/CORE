# Module migration and rollback

The reference checkout is `217ee3a5` with core-shared at
`4f2a09c2e167ba79a37e8097ee6c64c4ae0c31f0`. See the
[baseline and results](../validation/BASELINE.md) for actual runs. This is
a map of the changes and the gates for future moves.

| Phase | Change | Gate |
| --- | --- | --- |
| 0 | Record the original build, types, tests and handler surfaces | Distinguish original failures from regressions |
| 1 | Establish ownership in [ARCHITECTURE.md](../../ARCHITECTURE.md) and [AGENTS.md](../../AGENTS.md) | Review file and dependency paths |
| 2 | Pin the shared checkout and add contracts and a saved-case fixture | Verify Rust and TypeScript read the same fixture |
| 3 | Introduce the source alias and native bridge | Check all resolvers and production bundling |
| 4 | Move search UI, index lifecycle, API and tests | Search and app action suites |
| 5 | Move the remaining views, feature state and shared controls | Compare lazy imports and run component tests |
| 6 | Route native commands through small feature APIs | Snapshot equality, browser guards and mock payload checks |
| 7 | Separate the shell, menus, lifecycle and layout | Navigation, keyboard, save and close tests plus WebKit |
| 8 | Separate Rust startup, edition registration and format adapters | Compare handler lists and compile editions |
| 9 | Separate case files, SQLite ownership and recovery | Round trips, Save As and window isolation |
| 10 | Extract acquisition, hashing and verified export services | Known results, cancellation and readback checks |
| 11 | Remove obsolete internal aliases and import cycles | No missing mocks, unresolved types or extra eager viewer imports |
| 12 | Validate supported configurations | [Regression matrix](../validation/REGRESSION_MATRIX.md) |

## Working with existing branches

Keep unrelated edits in their own commits. Use Git rename detection to locate
a moved implementation, for example `git diff -M --summary 217ee3a5 HEAD`.
When integrating parallel work, compare the original and moved versions of
each changed module, including new tests and lazy imports. Preserve the
incoming behavior and use the new path. Run the feature's tests and command
inventory after resolving conflicts.

For rollback on a shared branch, revert dependent commits in reverse order
and rerun the relevant checks. The refactor does not require a database
downgrade. Keep the original checkout and copies of test cases available
for comparison. No change to a stored case is necessary to switch builds.
