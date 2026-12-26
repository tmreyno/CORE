# CORE Acquire Edition — Boundary Manifest

> **Purpose:** Defines the explicit API surface that was extracted into CORE-ACQ. In the CORE repo, this document is now a boundary reference only; standalone Acquire builds and releases belong in the CORE-ACQ repo, not here.

---

## Rust Backend Boundary

The desktop entry point in `src-tauri/src/lib.rs` selects the handler list in `src-tauri/src/app/full.rs` or `src-tauri/src/app/acquire.rs`.

- **`flavor-acquire`** — marker feature for acquire commands
- **`flavor-review`** — gates review-only modules and commands
- **`full`** = `flavor-review` + `flavor-acquire` + `ai-assistant` + `unrar` (default)
- **`acquire`** = `flavor-acquire` only

### Always-Compiled Modules (Shared)

These modules compile in ALL editions:

```
ad1, archive, commands, common, containers, database, ewf, formats,
l01_writer, logging, menu, project, project_db, raw, ufed, viewer (hex/text)
```

### Review-Only Modules (`#[cfg(feature = "flavor-review")]`)

```
activity_timeline, dedup, processed, project_comparison, project_recovery,
project_templates, report, search, workspace_profiles, workspace_profile_types,
workspace_profile_defaults, viewer::document (sub-module only)
```

### Command Registration

| Category | `run_acquire()` | `run_full()` |
|----------|:---:|:---:|
| Container ops (V1, V2, lazy loading) | ✅ | ✅ |
| Archive inspection (metadata, extraction, nested) | ✅ | ✅ |
| UFED, EWF/RAW verify, VFS | ✅ | ✅ |
| Hash (batch, queue) | ✅ | ✅ |
| System, portable, device, memory, triage | ✅ | ✅ |
| Companion files | ✅ | ✅ |
| Discovery (evidence files, streaming scan) | ✅ | ✅ |
| Discovery (processed DBs, case docs, COC forms) | ❌ | ✅ |
| Database (app-level) | ✅ | ✅ |
| Project DB (core: lifecycle, evidence, hashes, COC, collections, forms, exports, activity, ui_state) | ✅ | ✅ |
| Project DB (review: bookmarks, notes, tags, searches, case docs, processed DBs, FTS, annotations) | ❌ | ✅ |
| Project commands (create, load, save, backup) | ✅ | ✅ |
| Export (file copy) | ✅ | ✅ |
| Window management (new_window, labels) | ✅ | ✅ |
| **Archive creation (7z)** | ✅ | ✅ |
| **EWF/E01 export (libewf-ffi)** | ✅ | ✅ |
| **Raw disk image export** | ✅ | ✅ |
| **L01 export (pure-Rust)** | ✅ | ✅ |
| **AFF4 export** | ✅ | ✅ |
| Search (Tantivy) | ❌ | ✅ |
| Deduplication | ❌ | ✅ |
| Project merge | ❌ | ✅ |
| Document viewers | ❌ | ✅ |
| Reports + AI | ❌ | ✅ |
| Processed DBs (AXIOM, Cellebrite, Autopsy) | ❌ | ✅ |
| Workspace profiles, templates, timeline, comparison | ❌ | ✅ |

---

## Frontend Boundary

### Edition Detection (`src/utils/edition.ts`)

```typescript
const APP_EDITION = __APP_EDITION__;  // "full" | "acquire" (Vite define)
isAcquireEdition()  // true when edition === "acquire"
isFullEdition()     // true when edition !== "acquire"
```

Standalone Acquire build ownership has moved to the CORE-ACQ repo. Do not build or release CORE-Acquisition from this repo's package scripts, CI, or release workflow.

### Acquire-Only Frontend Files

These files exist ONLY for the Acquire edition:

**Components (`src/features/acquisition/components/`):**
- `AcquireCollectionSummary.tsx`
- `AcquireCollectionView.tsx`
- `AcquireDashboard.tsx`
- `AcquireExportView.tsx`
- `AcquireIdentifyView.tsx`
- `AcquireLayout.tsx`
- `AcquireProcessShell.tsx`
- `AcquireTriageView.tsx`
- `AcquireVerifyView.tsx`
- `StartSessionDialog.tsx`
- `SystemInfoPanel.tsx`
- `SelectionPhase.tsx`, `ProcessPhase.tsx`, `TaskCard.tsx` and `dashboardModel.ts`

**Hooks (`src/features/acquisition/hooks/`):**
- `types.ts`
- `useAcquisitionRunner.ts`
- `useAcquisitionSession.ts`
- `useImportAcquisitions.ts`

### Acquire-Eligible API Files

These API files invoke commands available in `run_acquire()`:

| File | Commands | Category |
|------|----------|----------|
| `aff4Export.ts` | `aff4_create_image`, `aff4_cancel_export` | Acquire |
| `archiveCreate.ts` | `create_7z_archive`, `test_7z_archive`, `estimate_archive_size`, `cancel_archive_creation`, `repair_7z_archive`, `validate_7z_archive`, `extract_split_7z_archive`, `encrypt_data_native`, `decrypt_data_native`, `get_last_archive_error`, `clear_last_archive_error` | Acquire |
| `commands.ts` | Container ops, lazy loading, hash queue, DB ops, opener | Shared |
| `companion.ts` | `write_companion_file`, `read_companion_file`, `find_companion_file` | Shared |
| `device.ts` | `check_privilege`, `get_device_size`, `list_physical_disks`, `request_elevation`, `read_raw_device` | Acquire |
| `drives.ts` | `list_drives`, `check_path_writable`, `remount_read_only`, `restore_mount` | Shared |
| `ewfExport.ts` | `ewf_create_image`, `ewf_cancel_export`, `ewf_read_image_info`, `ewf_get_version` | Acquire |
| `exportHistory.ts` | `project_db_get_exports`, `project_db_delete_export` | Shared |
| `fda.ts` | `check_full_disk_access`, `open_full_disk_access_settings` | Shared |
| `fileExport.ts` | `export_files`, `cancel_export` | Shared |
| `l01Export.ts` | `l01_create_image`, `l01_cancel_export`, `l01_estimate_size` | Acquire |
| `memory.ts` | `memory_capture_info`, `memory_capture`, `memory_capture_cancel` | Acquire |
| `portable.ts` | `portable_get_status`, `portable_ensure_dirs` | Shared |
| `rawExport.ts` | `raw_create_image`, `raw_cancel_export` | Acquire |
| `segmentHash.ts` | `hash_container_segments` | Acquire |
| `triage.ts` | `triage_get_profiles`, `triage_collect`, `triage_cancel` | Acquire |

### Review-Only API Files (NOT in Acquire)

| File | Commands | Category |
|------|----------|----------|
| `dedup.ts` | `dedup_analyze`, `dedup_enrich_hashes`, `dedup_export_csv` | Review-only |
| `projectMerge.ts` | `project_merge_analyze`, `project_merge_execute` | Review-only |
| `search.ts` | `search_open_index`, `search_close_index`, `search_delete_index`, `search_get_stats`, `search_index_container`, `search_index_all`, `search_rebuild_index`, `search_query` | Review-only |

### Ambiguous / Utility API Files

| File | Notes |
|------|-------|
| `importAcquisitions.ts` | Calls `scan_for_acquisitions` — registered in both editions |
| `lzmaApi.ts` | Calls `compress_to_lzma*`, `decompress_lzma*` — utility, may not be registered in acquire |
| `index.ts` | Barrel export only |

### Shared Export Hooks (`src/features/export/hooks/`)

These hooks are used by BOTH editions (they manage acquisition workflows):

- `types.ts` — shared type definitions
- `companionHelper.ts` — companion file + evidence collection auto-creation
- `useAff4ExportState.ts` — AFF4 export state
- `useEwfExportState.ts` — E01/EWF export state
- `useExportCommon.ts` — shared source/destination/drive state
- `useL01ExportState.ts` — L01 export state
- `useMemoryDumpState.ts` — memory capture state
- `useNativeExportState.ts` — 7z archive + file copy export state
- `useRawExportState.ts` — raw disk image export state
- `useTriageState.ts` — triage collection state

### Edition checks and imports

Find runtime guards with `rg 'isAcquireEdition|isFullEdition' src`.
Acquisition components use shared UI from `src/shared/components`, drive
and device APIs from `src/features/acquisition/api`, and the export workflow
from `src/features/export`. The dashboard also uses project history and
settings. Keep review-only imports out of the acquisition feature.

Run `npm run check:contracts` to compare both handler lists and check direct
acquisition dependencies. The [boundary checker](../scripts/validation/check-boundaries.mjs)
inspects static imports, literal lazy imports and re-exports. It does not
establish transitive isolation.

### Verification

The [regression matrix](validation/REGRESSION_MATRIX.md) covers the full
desktop application and the reduced Cargo configurations. CORE-ACQ owns its
own packaging, releases and standalone UI acceptance tests.
