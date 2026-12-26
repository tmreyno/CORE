# CORE-FFX architecture

The desktop executable starts in [main.rs](src-tauri/src/main.rs). Tauri opens
[index.html](index.html), which mounts [the Solid root](src/index.tsx). The shell
coordinates a window's project, selection, viewers, menu and jobs.

| Change | Start here |
| --- | --- |
| Window layout or shortcuts | [App shell](src/app/AppShell.tsx), [setup order](src/app/useAppShell.ts) and [keyboard shortcuts](src/app/menus/useShortcuts.tsx) |
| Examiner workflow | [Feature map](docs/architecture/FRONTEND.md) |
| Native request or response | [Command contracts](docs/architecture/COMMANDS.md) |
| Background work, storage or OS integration | [Backend map](docs/architecture/BACKEND.md) |
| Evidence reader or writer | [Forensic libraries](docs/architecture/FORENSIC_LIBRARIES.md) |
| Build dependencies and editions | [Dependency guide](docs/architecture/DEPENDENCIES.md) |
| Regression checks | [Validation matrix](docs/validation/REGRESSION_MATRIX.md), [migration record](docs/development/REFACTOR_PLAN.md) and [integration and acceptance checks](docs/validation/PROMOTION.md) |

## Trace one operation

1. [SearchPanel](src/features/search/components/SearchPanelComponent.tsx) collects a query.
2. [Application actions](src/app/hooks/useAppActions.ts) coordinate the search and fallback.
3. [The search API](src/features/search/api/search.ts) passes the options to
   `search_query` via [the bridge](src/infrastructure/tauri/invoke.ts).
4. [Rust commands](src-tauri/src/commands/search.rs) choose the index for the
   invoking window. [The query engine](src-tauri/src/search/query.rs) performs the search.
5. The feature renders results. [Index lifecycle](src/features/search/hooks/useSearchIndex.ts)
   deals with opening, indexing, progress, cancellation and shutdown.

## Compatibility boundaries

Keep Rust module organization independent of serialized names. A module move
must preserve handler names, payload keys, events, window scopes and edition
availability. An API change needs explicit tests on both sides.

The [case model](docs/CASE_DATA_MODEL.md) covers the JSON project, SQLite
records and associated index. Keep existing cases readable. Exercise upgrades
against temporary copies. Never use a source image as an output destination.
When changing a reader or writer, compare known content and verification results
as described in [the verification model](docs/HASH_VERIFICATION_MODEL.md).
