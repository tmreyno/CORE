# CORE-FFX Code Bible

Start at [the architecture map](ARCHITECTURE.md) for ownership and entry points. This guide describes runtime flows, shared terms and cross-language types.

## Scope

- Directory structure and entry points
- Module responsibilities (frontend and backend)
- Runtime flows and IPC contracts
- Shared glossary and invariants

## Architecture Overview

- **Frontend**: SolidJS + TypeScript (Vite) in `src/`
- **Backend**: Rust + Tauri v2 in `src-tauri/`
- **IPC**: `tauri::command` (Rust) + `invoke()` (TS) + event emission
- **Storage**: SQLite case DB + `.cffx` session files + `.ffxdb` per-project database

## Directory Map

```text
CORE-FFX/
├── README.md                    # Project overview
├── HELP.md                      # Quick help
├── CODE_BIBLE.md                # This document
├── CHANGELOG.md                 # Version history
├── CONTRIBUTING.md              # Developer workflow
├── SECURITY.md                  # Security policy
├── docs/                        # Technical documentation
│   ├── archive/                 # Historical docs (dated)
│   ├── AD1_ARCHITECTURE_DIAGRAMS.md
│   ├── AD1_FILE_STRUCTURE_COMPLETE.md
│   ├── LIBEWF_ANALYSIS.md
│   ├── SEVENZIP_FFI_API_REFERENCE.md
│   └── UI_CONSTANTS_REFERENCE.md
├── src/                         # Frontend (SolidJS + TypeScript)
├── src-tauri/                   # Backend (Rust + Tauri)
│   ├── examples/                # Terminal-runnable benchmark and diagnostics examples
│   │   └── logical_container_benchmark.rs  # Compares 7z Store, AFF4 Stored, and L01 None creation + reopen + output hashing
├── libewf-ffi/                  # Safe Rust FFI bindings for libewf 20251220 (EWF read/write)
└── sevenzip-ffi/                # C library + Rust FFI for 7z archive creation (LZMA SDK 24.09)
```

## Frontend (`src/`)

[The feature map](docs/architecture/FRONTEND.md) lists each workflow and
the entry points for its UI, state and native API. The following roots
describe which dependencies a new module should have.

| Directory | Role |
| --- | --- |
| `app/` | Window setup, menus, layout, navigation and lifecycle |
| `features/` | Workflow components, hooks, APIs, state, styles and tests |
| `shared/` | Reusable controls, hooks and presentation utilities |
| `infrastructure/` | Native bridge and platform integration |
| `types/`, `utils/` | Cross-feature types and utility functions |
| `api/`, `components/`, `hooks/` | Existing aggregate exports for callers |
| `styles/`, `templates/` | Common style rules and templates |

## Styling Architecture

```text
┌─────────────────────────────────────────────────────────────────┐
│                    CSS Architecture                              │
├─────────────────────────────────────────────────────────────────┤
│  1. variables.css    → Design tokens (CSS custom properties)     │
│  2. tailwind.config  → Tailwind theme extension (uses tokens)    │
│  3. index.css        → Base styles + @tailwind directives        │
│  4. App.css          → App-specific styles + fonts               │
└─────────────────────────────────────────────────────────────────┘
```

**Key files:**
- `src/styles/variables.css` - Single source of truth for colors, spacing, sizing
- `tailwind.config.js` - Extends Tailwind with CSS variable references
- `src/index.css` - Base layer, components layer, utilities
- `src/features/acquisition/components/AcquireProcessShell.tsx` - Acquire-only workflow shell, flat sections, and process callouts
- `postcss.config.js` - PostCSS plugins (Tailwind, Autoprefixer)

**Color system:** Use semantic color classes (`bg-bg`, `text-txt`, `border-border`) that reference CSS variables for theme support.

**Container type colors:** `type-ad1`, `type-e01`, `type-l01`, `type-raw`, `type-ufed`, `type-archive`

**Acquire workflow rule:** Acquire process views already render inside `AcquireLayout`, so they should use the flat workflow shell classes from `src/features/acquisition/components/AcquireProcessShell.tsx` instead of stacking old desktop `card`, `info-card`, and extra panel headers inside each process step. `src/features/acquisition/components/AcquireProcessShell.tsx` is the shared wrapper for consistent back navigation, titles, and header actions across collection, triage, export, verify, and identify-style flows. In the Acquire routed export flow, `ExportPanelComponent` hides its triage tab because triage is handled by the dedicated `AcquireTriageView` route.

## Backend (`src-tauri/src/`)

The [backend map](docs/architecture/BACKEND.md) explains startup, window
lifetime, service calls and storage. [Forensic libraries](docs/architecture/FORENSIC_LIBRARIES.md)
maps each adapter to its implementation and tests.

| Module | Responsibility |
| --- | --- |
| `main.rs`, `lib.rs` | Process entry, public exports and edition selection |
| `app/` | Native startup, menus and full and acquisition registrations |
| `commands/` | Tauri request arguments, window context and progress events |
| `services/` | Acquisition, hashing and verified export operations |
| `project/`, `storage/` | Project types, merge, case files, SQLite sessions and recovery |
| `adapters/`, `infrastructure/` | Format bridges, paths, logging and common helpers |
| `search/`, `viewer/`, `processed/`, `report/`, `dedup/` | Review and analysis |

Use the [command inventory](docs/architecture/COMMANDS.md) when changing
an IPC name, argument, response or edition.

### libewf-ffi (Workspace Crate)

```text
libewf-ffi/                      # Safe Rust FFI bindings for libewf 20251220
├── src/
│   ├── lib.rs                   # Crate root, re-exports
│   ├── ffi.rs                   # Raw FFI bindings to libewf C functions
│   ├── reader.rs                # EwfReader — read/verify EWF images
│   ├── writer.rs                # EwfWriter — create EWF images
│   └── error.rs                 # EwfError type
├── tests/
│   ├── read_test.rs             # Reader tests (22 tests)
│   └── write_test.rs            # Writer tests (16 tests)
└── Cargo.toml
```

**Two EWF modules exist — do NOT confuse:**
- `libewf-ffi/` — C FFI wrapper for EWF **creation** (write) and **metadata reading**
- `src-tauri/src/adapters/ewf/` — Pure-Rust EWF **parser** for container **browsing, verify, VFS**

### sevenzip-ffi (Workspace Crate)

```text
sevenzip-ffi/                    # C library + Rust FFI for 7z archive creation (LZMA SDK 24.09)
├── src/
│   ├── lib.rs                   # Rust FFI wrapper (SevenZip, CompressOptions, StreamOptions)
│   ├── archive_create.c         # Single-volume 7z archive creation
│   ├── archive_create_multivolume.c  # Split/multi-volume 7z archive creation
│   ├── utf8_utf16.h             # UTF-8 → UTF-16LE filename encoding
│   └── ffi_interface.c          # FFI entry points
├── include/
│   └── 7z_ffi.h                 # Public C API header
├── lzma/C/                      # LZMA SDK 24.09 C source files (86 files)
├── build/
│   └── lib7z_ffi.a              # Pre-built static library (macOS arm64)
├── tests/                       # Rust integration tests
├── build.rs                     # Cargo build script
├── CMakeLists.txt               # C library build configuration
└── Cargo.toml
```

**Critical invariants:**
- UTF-16LE filenames via `utf8_to_utf16le()` — NEVER use ASCII-only loop
- Dictionary sizes must match SDK 24.09 defaults
- Dynamic header allocation (no fixed buffers)
- LZMA SDK version 24.09 — do NOT downgrade

## Runtime Flows

### Evidence Scan

1. UI selects a directory
2. `scan_directory*` commands discover containers
3. Backend emits `scan-file-found` events
4. UI builds discovered file list and loads `ContainerInfo`

### Container Browsing

1. UI calls `logical_info` or `logical_info_fast`
2. Backend detects format and extracts metadata
3. AD1 tree is lazy-loaded via V2 APIs (`container_get_root_children_v2`, `container_get_children_at_addr_v2`)

### Hash Verification

1. UI selects algorithm
2. Backend hashes container (format-specific commands)
3. Backend emits `verify-progress` or `batch-progress`

### File Viewing

1. UI requests file info via `universal_get_info`
2. Backend detects format and returns viewer hint
3. Frontend renders with appropriate viewer component
4. Content fetched via `universal_read_text`, `universal_read_data_url`, etc.

### Deferred Startup (`useAppLifecycle`)

1. App mounts, `useAppLifecycle` runs
2. After 100ms: theme sync, preference effects
3. After 300ms: startup tips (random selection from ~15 tips)
4. After 500ms: version check (`get_app_version`), FDA advisory check (macOS only)
5. Guards: each step runs only once via ref flags, no-ops if preferences disable them

### Acquisition + Companion Flow

1. User configures export (E01/L01/AFF4/Raw/7z/memory/triage)
2. `dbSync.insertExport()` creates `export_history` record
3. Backend `invoke()` runs acquisition with progress events
4. On success: `companionHelper.handleAcquisitionComplete()` runs (fire-and-forget)
   - Writes `.ffx-companion.json` sidecar alongside output
   - Creates `evidence_collections` + `collected_items` records in `.ffxdb`
5. `dbSync.updateExport()` marks export as completed/failed

### Reports

1. UI builds a report model
2. Backend generates PDF/DOCX/HTML/Markdown
3. Optional Typst and AI features are gated by build flags

## Type Alignment (Frontend ↔ Backend)

Keep TypeScript and Rust types synchronized:

| Frontend | Backend |
|----------|---------|
| `src/types.ts` | `src-tauri/src/formats.rs`, `src-tauri/src/adapters/containers/types.rs` |
| `src/types/processed.ts` | `src-tauri/src/processed/types.rs` |
| `src/types/project.ts` | `src-tauri/src/project/types.rs` |
| `src/types/projectDb.ts` | `src-tauri/src/storage/project_db/types.rs`, `src-tauri/src/commands/project_db/` |
| `src/types/database.ts` | `src-tauri/src/storage/database.rs` |
| `src/features/reporting/api/types.ts` | `src-tauri/src/report/types.rs` |
| `src/features/export/api/ewfExport.ts` | `src-tauri/src/commands/ewf_export.rs` |
| `src/features/export/api/l01Export.ts` | `src-tauri/src/commands/l01_export.rs`, `src-tauri/src/adapters/l01_writer/types.rs` |
| `src/features/acquisition/api/drives.ts` | `src-tauri/src/commands/system.rs` (DriveInfo, MountResult) |
| `src/features/export/api/lzmaApi.ts` | `src-tauri/src/commands/archive/tools.rs` |
| `src/features/export/api/archiveCreate.ts` | `src-tauri/src/commands/archive_create.rs` |
| `src/features/projects/api/projectMerge.ts` | `src-tauri/src/project/merge.rs`, `src-tauri/src/project/merge_types.rs`, `src-tauri/src/commands/project_merge.rs` |
| `src/features/export/api/aff4Export.ts` | `src-tauri/src/commands/aff4_export.rs` |
| `src/features/export/api/rawExport.ts` | `src-tauri/src/commands/raw_export.rs` |
| `src/features/acquisition/api/device.ts` | `src-tauri/src/commands/device.rs` |
| `src/features/acquisition/api/memory.ts` | `src-tauri/src/commands/memory_capture.rs` |
| `src/features/triage/api/triage.ts` | `src-tauri/src/commands/triage.rs` |
| `src/features/search/api/search.ts` | `src-tauri/src/search/` (query.rs, indexer.rs, mod.rs) |
| `src/features/deduplication/api/dedup.ts` | `src-tauri/src/dedup/` |
| `src/features/export/api/companion.ts` | `src-tauri/src/commands/companion.rs` |
| `src/features/acquisition/api/importAcquisitions.ts` | `src-tauri/src/commands/companion.rs` (`scan_for_acquisitions`) |
| `src/features/export/api/exportHistory.ts` | `src-tauri/src/commands/project_db/` (export commands) |
| `src/infrastructure/tauri/portable.ts` | `src-tauri/src/commands/portable.rs` |
| `src/infrastructure/tauri/fda.ts` | `src-tauri/src/commands/system.rs` (FDA check) |
| `src/features/hashing/api/segmentHash.ts` | `src-tauri/src/commands/hash.rs` (segment hash) |

## Glossary

| Term | Definition |
|------|------------|
| **Artifact** | A record extracted from a processed database |
| **Container** | A forensic evidence file (AD1, E01, L01, Raw, UFED, Archive) |
| **ContainerInfo** | Unified metadata for a container |
| **ContainerKind** | Enum identifying the container type |
| **DiscoveredFile** | A container found during directory scanning |
| **DriveInfo** | OS disk/volume metadata (device, mount, size, read-only, system disk) |
| **Evidence tree** | Lazy-loaded AD1 file tree (addresses for hex navigation) |
| **Extension** | A plugin with a manifest and category (viewer, parser, exporter) |
| **Project file** | `.cffx` session state file |
| **Segment** | One file in a multi-part container (.E01, .E02, .ad2) |
| **SplitSizeSelector** | Shared UI for split/segment size (values in MB, backend expects bytes) |
| **UniversalFormat** | Detected file format for viewer routing |
| **ViewerType** | Category of viewer (Text, Image, Pdf, Binary, etc.) |
| **WorkspaceMode** | Active preset controlling which feature modules are visible |
| **FeatureModule** | One of 6 toggleable UI module groups (forensicExplorer, evidenceCollection, etc.) |
| **CompanionFile** | `.ffx-companion.json` sidecar written alongside every acquisition output |
| **PortableMode** | Zero-footprint runtime mode detected via marker file or removable media |
| **EMA** | Exponential Moving Average — used for smoothed throughput + ETA in progress tracking |
| **TriageProfile** | Named set of artifact categories for quick forensic collection |
| **AcquireView** | One of 7 views in the Acquire edition (dashboard, identify, export, browse, verify, collection, triage) |

## Invariants

- **Read-only evidence**: Source files are never modified
- **Path traversal sanitization**: Backend utilities validate all paths
- **Hash verification**: Prefer stored hashes when present
- **Progress events**: Long operations emit events for UI responsiveness
- **Export defaults**: All compression = "none"/Store, all splits = 2048 MB (2 GB)
- **Split size units**: Frontend stores MB, backend expects bytes — always convert with `* 1024 * 1024`
- **Drive mount restoration**: Always restore drive mount state in `.finally()` after imaging
- **Library name**: Use `ffx_check_lib` for test imports

## Documentation References

### Frontend

- `src/components/README.md` - Component catalog
- `src/hooks/README.md` - State management hooks
- `src/styles/README.md` - Tailwind CSS styling guide
- `src/features/reporting/api/README.md` - Report API
- `src/extensions/README.md` - Extension system
- `src/utils/README.md` - Utility helpers

### Backend

- `src-tauri/src/README.md` - Backend module reference
- `src-tauri/src/adapters/containers/README.md` - Container abstraction
- `src-tauri/src/report/README.md` - Report generation
- `docs/formats/FFX_PROJECT_FORMAT.md` - Project file schema
- `docs/formats/AXIOM_DATABASE_BIBLE.md` - AXIOM reference

### AI Coding

- `.github/copilot-instructions.md` - AI agent guidance

---

*Last updated: July 15, 2025*
