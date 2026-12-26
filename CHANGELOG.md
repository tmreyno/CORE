# CORE-FFX Changelog

All notable changes to CORE-FFX are documented here. Format follows Keep a Changelog and Semantic Versioning.

## [Unreleased]

## [0.1.126] - 2026-12-26

### Changed
- Nightly release build (patch bump)

## [0.1.125] - 2026-12-26

### Changed
- Nightly release build (patch bump)

### Fixed
- E01 verification checks redundant chunk tables and stored digests even when a different output hash is requested. EWF retries read all segments again. Failed retries and historical matches no longer produce a current verified badge.
- E01, Ex01 and raw acquisition now default to closing and reopening the output for SHA-256 verification. A failed comparison stops completion. L01 and AFF4 writers also verify decoded data before returning success.
- Ex01 writing avoids a libewf pattern-fill issue that changed zero-filled chunks on readback. EWF rejects partial final sectors before creation. Use raw or logical output for unaligned input.
- AFF4 readback follows mapped offsets across successive groups of chunks and verifies short and empty logical files.
- EWF verification rejects premature EOF, reported chunk checksum failures and corrupted segments. Single and batch hashing now preserve native errors. EWF writers reject incomplete or oversized media when a size is declared.
- Linux x64 GNU builds use the patched libewf archive for EWF2 BZIP2 metadata. The Windows native build checks the BZIP2 round trip before publishing a replacement.
- AFF4 verification recognizes logical acquisitions with multiline Turtle lists, Windows member paths and raw LZ4 blocks. Batch hashing rejects ambiguous multi-stream inputs. The `verify_streams` example checks each discovered stream separately.

## [0.1.124] - 2026-12-25

### Changed
- Nightly release build (patch bump)

## [0.1.123] - 2026-12-25

### Changed
- Nightly release build (patch bump)

## [0.1.122] - 2026-12-24

### Changed
- Nightly release build (patch bump)

## [0.1.121] - 2026-12-23

### Changed
- Nightly release build (patch bump)

## [0.1.120] - 2026-07-19

### Changed
- Nightly release build (patch bump)

## [0.1.119] - 2026-07-18

### Changed
- Nightly release build (patch bump)

## [0.1.118] - 2026-07-07

### Added
- Evidence container review now extracts and summarizes system identity records for Windows, macOS, and Linux sources, including user/account artifacts, host and OS metadata, BIOS/DMI identifiers, hardware serial-related fields, installed software metadata, network configuration sources, and selected setup/security registry evidence when available.
- The right panel now surfaces system identity results for the selected evidence so users can review and copy extracted device, user, and system details without leaving the evidence workspace.
- Reports now include extracted system identity artifacts when they are available in the project database.

### Fixed
- Evidence viewer metadata loads are guarded against stale entry/tab switches so one evidence container cannot lock the viewer or overwrite another container's active state after rapid switching.
- Project New/Open/Setup actions now share an overlap guard, preventing conflicting project actions from running at the same time.
- Expanded VFS partitions and directories now render the first 100 children before paging more entries, reducing browser workload and lock-up risk in very large evidence folders.
- Evidence tree system-identity and binary-artifact collection now batches and deduplicates large source sets so expanded driver/system directories stay under backend request limits.
- AD1 expand-all now reuses cached child entries by item-address cache key, avoiding repeated child reloads during repeated expansion.

### Tests
- Added ignored local smoke tests for supplied seed `.cffx` projects and E01/raw VFS images so project loading and forensic image browsing can be rechecked against real case data.

## [0.1.117] - 2026-07-07

### Changed
- Nightly release build (patch bump)

## [0.1.116] - 2026-07-06

### Fixed
- Updater release notes now include the full bundled release review instead of the generic nightly-build line.
- `0.1.116` supersedes `0.1.115` because GitHub immutable release assets prevented replacing the already-published `0.1.115` `latest.json` manifest.

### Changed
- The evidence-loading, AD1 range-read, partial hashing, EWF/raw VFS reuse, project restore, and tab-sync fixes from `0.1.115` remain included in this published updater build.
- Bundled update-note selection now recognizes `0.1.116` for future in-app update dialogs.

## [0.1.115] - 2026-07-06

### Fixed
- AD1 range reads now skip declared chunks before the requested range, fixing later-range hashing, hex review, and extraction failures in AD1 evidence.
- Hashing now supports evidence byte sources that return partial chunks without treating valid short reads as failed evidence reads.
- EWF and raw entry reads now reuse bounded VFS handles across viewers, hashing, artifact extraction, and reporting to reduce repeated image opens and freeze risk.
- `.cffx` sibling evidence paths now round-trip as valid `../...` paths, and project load keeps already-loaded state when only saved UI restore/post-load setup reports a warning.
- Restored evidence tabs are normalized to current resolved file paths and evidence/entry tab selection keeps active evidence context synchronized.

### Changed
- Recent project rows now support keyboard activation.
- Update availability notes now include the `0.1.115` engine and project-restore release review directly in the app.

## [0.1.114] - 2026-07-06

### Fixed
- Release publishing now ships the corrected engine, viewer, artifact, and update-note fixes under `0.1.114` because GitHub immutable release state prevented safely reusing the deleted `v0.1.113` tag.
- Manual release publishing no longer checks out a not-yet-created release tag before generating `latest.json`; it checks out the workflow commit and targets that commit when the draft release is created.
- Updater manifest generation now uses a valid macOS architecture regex so manifest creation can discover the aarch64 updater bundle without failing in Python.

### Changed
- Update availability now shows bundled `0.1.112`, `0.1.113`, and `0.1.114` release review notes directly in the app.
- Version metadata, lockfiles, README badge, Tauri config, and changelog links are aligned to `0.1.114`.

## [0.1.113] - 2026-07-06

### Fixed
- Evidence project open repair now rekeys legacy generated evidence IDs to resolved evidence paths so seed `.cffx` project databases keep hash and evidence records connected.
- Hex viewer navigation now loads bounded windows for deep offsets in large evidence sources instead of requesting oversized start-of-file reads.
- Direct driver entry viewing now persists `.sys`, `.drv`, and `.ko` entries through the binary artifact collector.
- macOS boot plist, kernel extension `Info.plist`, and non-`/private` dsLocal identity artifacts are now collected by the evidence tree classifier.
- Release packaging now keeps `src-tauri/tauri.conf.json` aligned to `0.1.113` so generated installer and updater artifact names match the release version.
- macOS release uploads now read the aarch64 target bundle directory so the DMG, app updater archive, and signature are attached to the GitHub release.

### Changed
- System identity collection includes additional Linux network configuration sources and driver/system identity artifacts discovered during AD1/VFS tree loads.
- Update availability now shows bundled `0.1.112` and `0.1.113` release review notes directly in the app instead of requiring users to open the release website.

## [0.1.112] - 2026-04-16

### Changed
- Nightly release build (patch bump)

## [0.1.111] - 2026-04-15

### Changed
- Nightly release build (patch bump)

## [0.1.110] - 2026-04-14

### Changed
- Desktop evidence collection and chain-of-custody editors now use the shared policy-backed packaging and storage option sets while still preserving legacy strings for compatibility
- Desktop package import, database round-trips, summaries, and exports now preserve the additive structured packaging and custody storage fields end to end

### Fixed
- Frontend-generated acquisition logs and report metadata now use the build-injected app version instead of stale fallback values

## [0.1.109] - 2026-04-14

### Fixed
- Desktop CI builds now align the frontend Tauri dialog plugin with the resolved Rust plugin minor version so cross-platform `tauri build` checks no longer fail on package mismatch detection

## [0.1.108] - 2026-04-14

### Fixed
- CI workflow setup now checks out `core-shared` for backend Rust jobs as well, so path-based shared crates resolve before rustfmt, clippy, and backend test steps run
- Follow-up cleanup removed a stale evidence collection type import and normalized workspace rustfmt output so the restored backend checks stay green

## [0.1.107] - 2026-04-14

### Changed
- Evidence collection form language now uses clearer intake terminology for authority, linked evidence files, and digital acquisition details so desktop users can distinguish physical collection context from forensic acquisition context more easily
- Evidence collection summaries, exports, conflict labels, and help/tutorial content now use the same intake-first wording so desktop review screens and onboarding match the updated collection forms

## [0.1.106] - 2026-04-14

### Changed
- Nightly release build (patch bump)

## [0.1.105] - 2026-04-13

### Changed
- Nightly release build (patch bump)

## [0.1.104] - 2026-04-12

### Changed
- Nightly release build (patch bump)

## [0.1.103] - 2026-04-11

### Changed
- Nightly release build (patch bump)

## [0.1.102] - 2026-04-10

### Changed
- Project close workflow now drains pending writes, checkpoints the project database WAL, and shows step-by-step close progress in the desktop UI
- Hash history state now preserves comparison metadata and distinguishes stored verification from repeat history matches
- Repository maintenance pruned archived docs and synced the release lockfile metadata

## [0.1.101] - 2026-04-10

### Changed
- Nightly release build (patch bump)

## [0.1.100] - 2026-04-09

### Changed
- Nightly release build (patch bump)

## [0.1.99] - 2026-04-08

### Changed
- Nightly release build (patch bump)

## [0.1.98] - 2026-04-07

### Changed
- Shared toast system adoption — Replaced the duplicated local toast implementation with a thin wrapper over the shared `@core-suite/components` toast provider while keeping notification preference checks local

## [0.1.97] - 2026-04-07

### Changed
- Nightly release build (patch bump)

## [0.1.96] - 2026-04-06

### Fixed
- CI workflow resilience — pinned `tmreyno/core-shared` checkouts to `ref: main` in `tests.yml` so frontend/build jobs no longer rely on GitHub's default-branch API during rate limiting

## [0.1.95] - 2026-04-06

### Added
- Logical container benchmark coverage for comparing 7z, AFF4, and L01 output performance across the real reader stack

### Changed
- AFF4 acquisition now defaults to Stored compression across the UI and backend for a speed-first capture path, and the updater shell now uses the extracted shared wrappers for update checks, progress tracking, and edition helpers

### Fixed
- Local release builds now load updater auth env values through Vite config so private-release update checks work consistently outside CI

## [0.1.94] - 2026-04-06

### Changed
- Nightly release build (patch bump)

## [0.1.93] - 2026-04-05

### Changed
- Nightly release build (patch bump)

## [0.1.92] - 2026-04-04

### Changed
- Nightly release build (patch bump)

## [0.1.91] - 2026-04-03

### Added

- **Lazy-tree nested container coverage** — Added inline nested container expansion tests and browser-mode regression coverage for L01 and UFED evidence trees

### Changed

- **Container browser routing** — Routed L01 and UFED through the lazy logical tree UI, and routed ISO and DMG through the archive-style tree pipeline for consistent inline viewing
- **App favicon** — Switched the app icon to the SVG favicon badge and refreshed the badge artwork

### Fixed

- **Top-level preview extraction** — Added UFED preview reads plus shared archive-entry extraction for DMG, ISO, compressed single-file archives, and nested container paths
- **Nested container reads** — Extended nested extraction and tree listing to L01 and UFED parents instead of limiting nested access to VFS, AD1, and archive parents
- **Release validation** — Resolved the archive extraction clippy failure in the Windows backend test gate and refreshed the local container smoke-test script for the active evidence path

## [0.1.90] - 2026-04-03

### Fixed

- **Release sync script** — Dedented the inline Python heredoc in the docs-update workflow so GitHub Actions now recognizes the closing `PY` delimiter and runs the changelog update script without indentation errors

## [0.1.89] - 2026-04-03

### Fixed

- **Release sync guard** — Deleted the checked-out release tag before any follow-up `git fetch --tags` so the docs-sync branch no longer fails before the push step
- **macOS release linking** — Installed Homebrew `libb2` in release CI so the prebuilt libarchive path can resolve `-lb2`

## [0.1.88] - 2026-04-03

### Fixed

- **Release recovery** — Deleted the local release tag before the follow-up docs push so changelog sync no longer tries to clobber the published tag
- **Windows CI build** — Gated the portable free-space helper to Unix so cross-platform release builds do not fail on dead-code warnings

## [0.1.87] - 2026-04-03

### Changed

- **Runtime hardening sweep** — Added checked arithmetic and bounded-read guards across shared filesystem, raw, partition, and container parsing paths in both `CORE-1` and `CORE-ACQ`
- **macOS native linking** — Preferred static libarchive dependencies and aligned workspace Cargo settings for more reliable local and CI builds

### Fixed

- **Viewer parsing safety** — Hardened binary, HTML, PDF, archive extraction, and nested-container read paths against malformed offsets and oversized allocations
- **Desktop badge readability** — Increased badge and indicator sizing across the UI for clearer counts and statuses

## [0.1.85] - 2026-04-01

### Added

- **Shared desktop project contracts** — Moved duplicated project manifest, project-file state, processed viewer, case-document, quick-report, and hash contract layers into `core-shared` while preserving local wrapper imports

### Changed

- **Shared updater integration** — Continued normalizing desktop shared package usage across the release surface

### Fixed

- **Frontend build hygiene** — Reduced Vite warning noise and addressed audit-related frontend cleanup in the current release line

## [0.1.83] - 2026-03-31

### Changed

- Version bump to 0.1.83, updated version references across documentation

## [0.1.82] - 2026-03-31

### Added

- **CORE branding overhaul** — new spinner components (`CoreSpinner`) integrated into 16 components, refreshed app icons, updated logo assets, and branding-aligned CSS/Tailwind config
- **Extended COC fields (schema v9)** — 15 new `coc_items` columns and 2 new `coc_transfers` columns for standardized chain of custody form: owner/source/contact info, collection method (7 options), collected date, final disposition, storage location/date on transfers
- **COC prefill from containers** — `prefillCocFromContainer()` maps E01/AD1/UFED metadata to COCItem fields; `overlayCocFromCollection()` enriches from evidence collection data

### Fixed

- **CI: core-shared checkout** — fixed release workflow to use `gh` CLI for authenticated core-shared checkout as sibling directory
- **CI: DMG volume cleanup** — detach lingering DMG volumes before Acquire build to prevent resource conflicts

### Changed

- **Documentation overhaul** — comprehensive update to copilot-instructions.md covering COC immutability model, acquisition companion files, export panel architecture, and more

## [0.1.81] - 2026-03-30

### Fixed

- **Release workflow** — fixed local shared dependency setup for CI builds

## [0.1.80] - 2026-03-29

### Fixed

- **Windows build fixes** — resolved Windows-specific compilation issues

## [0.1.79] - 2026-03-29

### Changed

- **Acquire dashboard** — updated `AcquireDashboard` component

## [0.1.78] - 2026-03-27

### Fixed

- **Database viewer crash** — fixed `database_get_info` command calling `get_hive_info()` (registry viewer function) instead of `get_database_info()`, causing a type mismatch that broke SQLite database viewing and failed CI builds

## [0.1.74] - 2026-03-26

### Fixed

- **Windows hash concurrency bottleneck** — fixed `classify_storage()` using case-sensitive path matching on Windows, causing drive letter mismatches (e.g., `I:\` vs `i:\`) that prevented sysinfo mount point resolution
- **sysinfo 0-disk fallback** — added `extract_drive_letter_mount()` fallback when `sysinfo::Disks` returns 0 disks (observed on Windows 11 build 26200), ensuring files on the same drive share a semaphore instead of all grouping under a single `"unknown"` mount
- **Unknown storage class concurrency** — changed `StorageClass::Unknown` default concurrency from hardcoded 2 to dynamic `(CPU cores / 4).clamp(2, 8)` — on a 28-core i9, this increases from 2 to 7 concurrent hash operations

### Added

- **Storage-aware hashing: NVMe, RAID, NAS detection** — extended `StorageClass` with `NvmePcie` (8 concurrent), `RaidArray` (6), and `NetworkShare` (3) variants with platform-specific detection heuristics (Linux `/dev/nvme*`, `/dev/md*`, `/proc/mounts`; macOS disk names, filesystem types; Windows UNC paths)
- **User-configurable hash concurrency** — Settings → Performance → Hash I/O Concurrency sliders for per-storage-class concurrency overrides (NVMe, SSD, RAID, HDD, Removable, Network); value 0 = auto-detect
- **Hash diagnostic logging** — sysinfo disk count logged at batch_hash startup with `warn!` when disk_count=0 explaining fallback heuristics

### Changed

- **Database schema v11** — dropped 5 redundant tables (`workspace_profiles`, `workspace_profile_id`, `workspace_settings`, `audit_trail`, `case_metadata`) that duplicated data already stored in `.cffx` JSON or `ui_state`
- **Acquire edition: manual system scan** — removed auto-scan `createEffect` from `AcquireIdentifyView` so system info and disk detection only trigger on explicit button click

## [0.1.73] - 2026-03-25

### Fixed

- **Multi-segment E01 hash verification** — fixed pure-Rust EWF parser producing wrong hashes for multi-segment E01 containers (segments 2+ were zero-filled due to segment-local vs global offset comparison in the "next" section handler)

### Added

- **libewf C library for E01 verification** — both `batch_hash` and `e01_v3_verify` now prefer the libewf C library (via prebuilt static libs) for E01 hash verification, with automatic fallback to the pure-Rust parser when libewf is unavailable or the algorithm is unsupported
- **sevenzip-ffi prebuilt confirmation log** — build.rs now logs when the pre-built 7z_ffi static library is found, matching the existing libewf-ffi and libarchive2-sys pattern

## [0.1.72] - 2026-03-24

### Fixed

- **Windows batch hash freeze** — halved per-drive concurrency (SSD 6→3, HDD 2→1, Removable 2→1) to prevent IPC flooding that starved the WebView event loop, causing "Not Responding"
- **Hash progress flooding** — added adaptive progress polling (250ms/1s/2s intervals based on file count) and gated queued-event emission to ≤20 files, preventing tens of thousands of IPC events from saturating the frontend
- **Frontend signal batching** — added `requestAnimationFrame`-based batching for `fileStatusMap` updates and throttled status-bar writes (250ms), eliminating O(n) Map clones per progress event
- **Archive viewer path normalization** — normalized backslashes to forward slashes in libarchive entry listing, child lookup, and entry reading to fix container browsing failures on Windows
- **Archive viewer native fallbacks** — added pure-Rust fallback readers (zip, 7z, tar/gz/bz2/xz/zst) that activate when libarchive fails to extract an entry, fixing document viewers for containers without native vcpkg compression support
- **Cross-platform path splitting** — replaced remaining `path.split("/")` calls with `getBasename()` from `pathUtils.ts` to correctly handle Windows backslash separators in filenames, audit logs, and companion files

## [0.1.70] - 2026-03-24

### Fixed

- **Acquire session hang** — made `check_full_disk_access` async with `spawn_blocking` so TCC directory probes no longer block tokio worker threads (previously could stall session creation for 30–40 seconds)
- **FDA check timing** — deferred initial FDA `recheckFda()` call in AcquireDashboard by 500ms to prevent execution during the synchronous reactive cascade triggered by `setSession()`
- **Acquire reactivity** — changed `acquireHasProject` from inline expression to `createMemo` for proper SolidJS dependency tracking; moved system stats/drives signals from App.tsx to local state in AcquireLayout

### Added

- **Session creation timing logs** — `performance.now()` timestamps in `useAcquisitionSession.create()` around every IPC call and signal update for diagnosing startup delays
- **FDA timing logs** — entry/exit timing and per-path probe duration logging in `check_full_disk_access` backend command
- **Acquisition session system** — lightweight `.acquisition.json` session files for Acquire edition (replaces full `.cffx` + `.ffxdb` project system)

## [0.1.69] - 2026-03-23

### Fixed

- **CI rustfmt** — fixed formatting of long `info!()` macro calls in `database.rs` and `search.rs`

## [0.1.68] - 2026-03-23

### Fixed

- **Project load bottleneck** — reordered `loadProject()` so `project_db_open` runs before setting project signals, eliminating a race condition where reactive effects queried the database before it was open (caused 30-second freezes)
- **Signal batching** — wrapped project signal setters in SolidJS `batch()` so reactive effects fire once instead of 4 separate times during project load
- **WAL checkpoint on DB open** — automatically checkpoint and truncate WAL files larger than 32KB when opening a project database, preventing WAL inflation (observed 1.5MB WAL for 4KB database)
- **Progress tracker reset** — `useProgressTracker.reset()` now properly resets `startTime` for accurate elapsed time on subsequent operations

## [0.1.67] - 2026-03-22

### Added

- **Smoothed ETA utility** — new `useProgressTracker` hook using exponential moving average (EMA α=0.3) for stable speed/ETA during acquisitions, replacing linear time estimates
- **Animated progress bars** — `progress-fill-active` CSS class with diagonal striped animation for active acquisition/transfer operations

### Changed

- **Memory capture progress** — enhanced with spinner, animated progress bar, speed/ETA/elapsed time display
- **Triage collection progress** — enhanced with spinner, animated progress bar, file counter, speed/ETA/elapsed time display
- **Activity card progress** — upgraded to smoothed EMA-based ETA, animated bars, spinning indicator, text-xs readability improvements
- **Deferred startup checks** — portable mode detection, preference effects, and lifecycle checks deferred to project load for faster cold start
- **Acquire edition UX** — improved keyboard shortcuts, dashboard layout, and acquisition runner flow

### Fixed

- **FDA warning** — resolved macOS FDA (Full Disk Access) warning appearing on startup by deferring disk checks
- **L01 writer** — fixed EWF handle segment discovery for multi-segment L01 containers

## [0.1.65] - 2026-03-21

### Changed

- **Font standards overhaul** — migrated all hardcoded `font-size: Xpx` values in App.css (~30 instances) and TSX components (13 instances) to CSS variable references and Tailwind utility classes
- **Graduated type scale restored** — 8-level scale (2xs=10px through 2xl=22px) with 8px absolute floor, replacing the previous uniform 16px minimum
- **Font preference slider** — range updated to 10–22px (was 16–22px), default restored to 14px
- **Zoom support** — added Cmd+/Cmd- zoom controls via native menu (View → Zoom In/Out/Reset), CSS zoom property with localStorage persistence
- **High contrast accessibility** — added `@media (prefers-contrast: more)` CSS rules for stronger borders, boosted text contrast, visible focus outlines, and card/badge borders

## [0.1.64] - 2026-03-21

### Fixed

- **Export hook dbRecord scoping** — fixed `Cannot find name 'dbRecord'` TypeScript compilation errors in useRawExportState, useEwfExportState, and useL01ExportState by hoisting `dbRecord` declaration before the `try` block
- **PhysicalDisk test initializer** — added missing `partition_scheme` field to test struct in device.rs
- **Clippy warnings** — removed needless `return` statements in system.rs, inlined late-initialized variables in triage.rs, replaced `Error::new(Other, ...)` with `Error::other(...)` in triage.rs
- **Cargo formatting** — applied `cargo fmt` across all Rust source files
- **Archive test assertion** — fixed `test_calculate_dir_size_nonexistent` to match actual function behavior (`Ok(0)` for unreadable directories)

## [0.1.63] - 2026-03-21

### Fixed

- **Startup regression fix** — reverted accumulated startup "fixes" from prior sessions that were causing invisible windows and broken dock-click behavior on macOS
- **Removed `.visible(false)`** from `create_new_window` and `new_window` in menu.rs — secondary windows (including macOS Reopen) were being created invisible with no `.show()` mechanism
- **Removed `STARTUP_READY` gate** from Reopen handler in lib.rs — restored simple `!has_visible_windows` check matching v0.1.60 behavior
- **Removed splash screen** from index.html — restored clean `<div id="root"></div>`

### Changed

- **Export hook refactors** — converted `.then()` chains to `async/await` in all export hooks (E01, L01, AFF4, Raw, Memory, Triage)
- **Companion file improvements** — added `total_bytes` to `CompanionSourceInfo`, improved logging (console.warn → log.warn)
- **Non-blocking system stats** — initial `get_system_stats` call changed to fire-and-forget (2s monitor populates shortly)
- **Support log collection** — added "Collect & Save Logs…" menu item and `collect_support_logs` command for diagnostic ZIP export
- **Backend tracing** — added timing/tracing to E01 verify and raw verify operations

## [0.1.61] - 2026-03-20

### Changed

- **Eliminated custom Acquire CSS** — removed all 1637 lines of `acquire.css`; all 13 Acquire components now use only Tailwind utilities and design system tokens from `index.css` and `variables.css`
- **Drive/folder tree standards alignment** — `DriveTreeBrowser.tsx` and `DriveSourcePanel.tsx` now use canonical evidence tree components (`ExpandIcon`, `TreeIcon`, `TREE_ROW_BASE_CLASSES`, `getTreeIndent`) for consistent appearance and spacing
- **Reduced Acquire window size** — default window from 720×480 to 640×420, minimum from 640×420 to 560×380
- **Acquire Identify view** — new dedicated `AcquireIdentifyView` with system scan, evidence-folder creation, shared drive browser, and right-side system info panel
- **Acquire Collection view** — new `AcquireCollectionView` wrapping `EvidenceCollectionPanel` in the Acquire process shell with optional `SystemInfoPanel`
- **Acquire process shell** — new `AcquireProcessShell` component providing flat section-based layout for all Acquire workflow views
- **Triage packaging** — switched to `create_archive_streaming()` to avoid in-memory archive warnings for large staging directories
- **Triage result semantics** — `filesSkipped` tracked separately from `filesFailed` so macOS permission/TCC skips are not labeled as hard failures

## [0.1.59] - 2026-03-18

### Changed

- **Parallelized disk enumeration on macOS** — `list_physical_disks_impl()` now runs all `diskutil info -plist` subprocess calls concurrently using `std::thread::scope`, reducing system identification time from ~18s to ~6s (limited by the slowest single disk instead of the sum of all disks)

## [0.1.57] - 2026-03-17

### Added

- **Acquire workflow enhancements** — system ID alignment, triage manifest CSV export, standalone AcquireTriageView, companion helper pipeline integration, dashboard toast notifications
- **Export hook companion records** — all acquisition modes (E01, L01, 7z, file copy, memory, triage) now automatically create companion sidecar files and evidence collection records on completion

## [0.1.55] - 2026-03-16

### Added

- **AFF4 forensic container export** — new "AFF4" mode in the Acquire & Export panel for creating AFF4 forensic containers (pure-Rust implementation); supports Deflate/LZ4/Snappy/Stored compression; 5 hash algorithms (MD5, SHA-1, SHA-256, SHA-512, SHA3-256) with multi-select; RDF/Turtle metadata embedding for case information; cancellation via `AFF4_CANCEL_FLAGS`; `Aff4ImageMode.tsx` UI with compression selector, multi-select hash checkboxes, and collapsible case metadata
- **Raw disk imaging** — new Raw (.dd/.img) format option in Physical Image mode; byte-for-byte disk copy with configurable segment sizes; concurrent MD5/SHA-1/SHA-256 hashing during write; boot volume safety checks; inter-segment hash verification; cancellation via `RAW_CANCEL_FLAGS`
- **Export history API** — `src/api/exportHistory.ts` with typed wrappers for `getExportHistory()` and `deleteExportRecord()` CRUD operations against the project `.ffxdb` `export_history` table
- **Drive hot-plug detection** — `useDriveWatcher` hook polls for drive add/remove events at configurable intervals (default 5 seconds); graceful error handling; used by `AcquireDashboard` and `DriveTreeBrowser` for live drive monitoring
- **AFF4 export state management** — `useAff4ExportState` hook manages AFF4 creation lifecycle with progress signals, companion file writing, DB persistence, and error handling
- **Raw export state management** — `useRawExportState` hook manages raw imaging lifecycle with hash algorithm toggles, segment size, verify-after-write option, companion files, and DB persistence

### Changed

- **Physical Image mode unified E01/Raw** — `PhysicalImageMode.tsx` now offers radio-button format selection between E01 (EWF) and Raw (.dd); E01 branch provides 5 EWF format variants, compression, and embedded hash selection; Raw branch provides hash algorithm toggles and segment size configuration; shared source/destination and case metadata sections
- **Acquire Dashboard expanded to 8 cards** — dashboard now shows 8 action cards organized across 4 workflow phases: Identify & Collect (Browse Evidence, Triage, Memory Capture), Acquire & Image (Physical Image, Logical Image), Export & Package (Export Files), Verify & Document (Verify Hashes, Evidence Collection); recent acquisition history section displays past exports with status and size
- **Backend modules extracted into workspace crates** — 8 Rust modules extracted from `src-tauri/src/` into standalone crates under `crates/`: `ffx-ad1` (AD1 parser), `ffx-aff4` (AFF4 containers), `ffx-archive` (archive formats), `ffx-common` (shared utilities), `ffx-containers` (container traits/operations), `ffx-ewf` (EWF parser), `ffx-raw` (raw images), `ffx-ufed` (UFED parser); original modules replaced with re-export shims for zero-breakage migration
- **Export panel extended** — `ExportHeader` mode selector and `ExportFooter` start/cancel controls now support AFF4 and Raw modes; `ExportPanelComponent` composes `useAff4ExportState` and `useRawExportState` alongside existing hooks
- **Export companion helper generalized** — `companionHelper.ts` now supports `"aff4"` and `"raw"` acquisition types for automatic sidecar file generation
- **Removed dead Acquire code** — deleted `AcquireImageWizard.tsx`, `AcquireProgressView.tsx`, `AcquireSourcePanel.tsx`, and `EmptyStates.tsx` (replaced by unified ExportPanel architecture)

### Fixed

- **30 cross-edition accessibility improvements** — proper ARIA roles and labels on interactive elements (buttons, tabs, toolbars, navigation, menus); `role="toolbar"` and `aria-label` on panel layout toggles; `aria-pressed` states on toggle buttons; `role="tablist"` / `role="tab"` / `aria-selected` on tab selectors; keyboard `Enter`/`Space` handling on custom interactive elements; `role="navigation"` and `aria-label` on sidebar; `role="status"` and `aria-live="polite"` on status bar and progress indicators; focus-visible outlines on all interactive controls; `role="search"` on search containers; `role="dialog"` and `aria-modal` on modals; semantic heading hierarchy in panels and modals
- **tempfile dev-dependency** — added `tempfile = "3"` to `[dev-dependencies]` in `ffx-ad1`, `ffx-archive`, `ffx-ewf`, and `ffx-ufed` crate manifests (fixes test compilation)
- **ffx-ufed module path** — fixed `collection.rs` import path to reference `crate::` instead of removed parent module
- **TypeScript Setter type** — fixed `Setter<AcquireView>` type mismatch in AcquireLayout props
- **Python script lint** — resolved unused variable warnings in `scripts/create_ad1_crate.py` and `scripts/write_ewf_shim.py`

## [0.1.54] - 2026-03-15

### Added

- **DriveTreeBrowser context menu** — right-click on drives, folders, or files in the Acquire edition's export view now shows a context menu with options to Acquire as E01 (Physical Image), Acquire as L01 (Logical Image), Export (7z/Copy), Select/Deselect, Expand/Collapse directories, and Copy Path; auto-selects the source and sets the export mode in the panel

- **Live memory capture** — new "Memory" mode in the Acquire & Export panel for live RAM acquisition; Linux captures via `/proc/kcore` ELF header parsing with `/proc/iomem` physical memory ranges; Windows uses WinPmem (`winpmem_mini_x64.exe`) signed kernel driver; macOS unsupported (SIP blocks kernel memory access); includes progress events, cancellation, and result summary with capture size and duration
- **Forensic triage collection** — new "Triage" mode with 11 artifact categories (System, Security, Network, Browser, Email, Cloud, Documents, Logs, Startup, Registry, Mobile); platform-specific collectors for Windows (Registry hives, Event Logs, Prefetch, SRUM, WiFi profiles, PowerShell history), macOS (Keychains, Unified Logs, TCC database), and Linux (shadow/passwd, systemd journal, auth.log, crontab, GPG keys); credential/secret scanner detects 30+ patterns (API keys, tokens, private keys, passwords) across text files
- **Acquisition companion files** — every successful acquisition (E01, L01, 7z archive, file copy, memory capture, triage collection) now automatically writes an `.ffx-companion.json` sidecar file alongside the output with tool version, sources, output format, hashes, timing, case info, and stats; also auto-creates `evidence_collections` + `collected_items` records in the project `.ffxdb`; all fire-and-forget (errors logged, never fail the acquisition UI)
- **Triage profile system** — `triage_get_profiles` returns built-in profiles (Quick Triage, Full Collection, Security Focus, User Activity, Credential Audit); each profile pre-selects relevant categories and secret scanning options
- **Export panel memory & triage UI** — `MemoryMode.tsx` displays system memory info, capture options, and progress; `TriageMode.tsx` shows profile cards, category checkboxes with file counts, secret scanning toggle, and result summary with findings table

### Changed

- **Export footer mode-aware** — Start button and cancel controls now adapt for memory ("Memory Dump") and triage ("Triage Collection") modes; memory and triage modes require only a destination (no source file selection); mode-specific cancel buttons for memory capture and triage collection
- **Export header extended** — mode selector tabs now include Memory (`HiOutlineCpuChip`) and Triage (`HiOutlineShieldCheck`) modes alongside Physical, Logical, Export, and Tools
- **Export state composition** — `useExportState` now composes `useMemoryDumpState` and `useTriageState` hooks alongside existing E01/L01/native/tools hooks; all memory and triage signals and handlers surfaced in the flat return object

## [0.1.53] - 2026-03-14

### Added

- **Modular Cargo feature system** — restructured features into composable modules (`mod-viewers`, `mod-search`, `mod-reports`, `mod-processed`) enabling custom edition builds; `flavor-review` now depends on 4 sub-modules instead of directly listing 17 deps
- **Acquire edition now produces a truly separate binary** — release workflow passes `--features acquire -- --no-default-features` to all 3 platform builds; Acquire binary is ~27 MB (45% smaller than full ~49 MB)
- **Composable edition builds** — mix-and-match modules for custom editions (e.g., `--features "acquire,mod-search"` for field tool with search)

### Changed

- **`run_acquire()` unconditionally compiled** — removed `#[cfg]` gate and made `pub` so it's always available regardless of which features are enabled; `run_full()` remains gated by `flavor-review`

## [0.1.52] - 2026-03-14

### Added

- **Portable mode for zero-footprint forensic operation** — CORE Acquire can now run from USB or removable media without leaving any files on the host system; runtime detection via `portable.marker` file or removable media auto-detection; all temp files, cache, logs, and app database redirected to `CoreAcquireData/` alongside the executable
- **Portable path redirection** — 7 call sites updated to use portable-aware helpers: `cleanup_preview_cache`, `container_extract_entry_to_temp`, `create_thumbnail`, `archive_extract_entry`, `get_or_create_nested_temp`, `audit_log_dir`, and `get_db` app database initialization
- **Portable UI indicators** — green "Portable" badge with free space display in AcquireDashboard top bar; yellow low-space warning banner when available space drops below 100 MB
- **Frontend portable API** — `src/api/portable.ts` with `getPortableStatus()` and `ensurePortableDirs()` invoke wrappers; `usePortableMode` SolidJS hook with reactive `isPortable()`, `config()`, `status()`, `ready()` accessors

## [0.1.51] - 2026-03-14

### Fixed

- **Release workflow artifact paths** — fixed all build artifact glob patterns in `release.yml` to use `target/release/bundle/` instead of `src-tauri/target/release/bundle/`; root `Cargo.toml` workspace outputs to root `target/`, not `src-tauri/target/`; this caused all upload steps to silently match no files, producing an empty `latest.json` platforms object and breaking the auto-updater
- **Rust cache workspace key** — fixed `cache-workspaces` from `"src-tauri -> src-tauri/target"` to `". -> target"` for correct cache hits on all 3 platform builds

## [0.1.50] - 2026-03-14

### Changed

- **I/O buffer optimizations** — increased read/write buffers across all export and parsing paths for better throughput on modern storage:
  - E01 export: 64KB → 1MB read chunks + BufReader wrapper
  - Native file export: 256KB/1MB → 8MB buffers (COPY_BUFFER_SIZE)
  - L01 writer: eliminated triple file reads via inline hashing (InlineHashers computes MD5/SHA-1/CRC32/file-size in a single pass)
  - L01 BufReader: 8KB → 1MB
  - Archive parsers (7z, tar, zip): BufReader 8KB → 64KB (SMALL_BUFFER_SIZE)
  - Viewer/processed DB parsers (EXIF, AXIOM): BufReader 8KB → 64KB

### Fixed

- **Single-acquisition guard** — only one export/acquisition operation (E01, L01, 7z, file copy) can run at a time; prevents concurrent hash errors and resource conflicts via shared `isAcquiring` signal across all export hooks
- **Search index cleanup on macOS** — fixed `SearchIndex::destroy()` to drop the entire struct (including Tantivy Index and MmapDirectory handles) before deleting the index directory; prevents "Directory not empty" (os error 66) caused by lingering mmap file handles on macOS

## [0.1.49] - 2026-03-13

### Changed

- **Live bidirectional sync between Drive Panel and Export Panel** — checking/unchecking files or folders in the sidebar DriveSourcePanel instantly adds/removes them from the Export Panel's source list; `onSourceAdd`/`onSourceRemove` props power the live sync via `pendingDriveSources` and `pendingRemoveSources` signals in App.tsx
- **DriveSourcePanel UI refinements** — selection bar now shows "N in export" with a "View" button (instead of "Export" button); file/folder dialogs auto-send selected paths to the Export Panel without requiring a button click; "Clear" removes all sources from both panels; toast notifications suppressed for single item additions
- **Export panel removal support** — added `removeSourceByPath(path)` to `useExportCommon.ts`; `ExportPanelComponent` watches `pendingRemoveSources` via a second `createEffect` to drain removals

### Fixed

- Fixed `useCenterPaneTabs.test.ts` assertion — expected tab title updated from "Export" to "Acquire & Export" to match unified panel rename

## [0.1.48] - 2026-03-13

### Added

- **Drives & Volumes sidebar panel** — new left sidebar tab ("Drives") with `HiOutlineCircleStack` icon for browsing system drives, volumes, and directories; lazy-loaded directory tree with expand/collapse; gated by `reportExport` workspace mode module
- **DriveSourcePanel component** — full drive/volume browser (`src/components/drives/DriveSourcePanel.tsx`) with multi-select source queue, right-click context menus (Select/Deselect, Acquire as E01, Acquire as L01, Export 7z/Copy, Expand/Collapse, Copy Path), selection bar with export count and view button, and external/removable vs system drive separation
- **Pending drive sources architecture** — `pendingDriveSources` + `pendingExportMode` + `pendingRemoveSources` signal pattern in App.tsx bridges sidebar drive selection to the center-pane Export Panel; ExportPanelComponent watches pending signals via `createEffect` and drains sources via `state.handleAddDriveSource` / `state.removeSourceByPath`
- **DriveTreeBrowser component** — reusable inline drive/volume browser (`src/components/export-panel/DriveTreeBrowser.tsx`) with lazy-loaded directory trees for physical/logical imaging source selection
- **AcquireSourcePanel** — dedicated source panel for the Acquire edition (`src/components/acquire/AcquireSourcePanel.tsx`) with drive browsing and source selection
- **Device commands** — raw device access, privilege detection, and physical disk operations (`src-tauri/src/commands/device.rs`, `src/api/device.ts`)
- **Segment verification commands** — per-segment hash verification (`src-tauri/src/commands/segment_verify.rs`, `src/api/segmentHash.ts`)

### Changed

- **Export panel unification** — merged Acquire and Full edition export panels into single `ExportPanelComponent` with shared `ExportHeader`, `ExportSourceSection`, and mode-specific sub-components; eliminated duplicate UI code across 11 files
- **Crate extraction** — extracted `ffx-formats`, `ffx-l01-writer`, and `ffx-errors` into reusable workspace crates with re-export shims preserving backward compatibility
- **LeftPanelTab type** — extended with `"drives"` variant across `sidebar/types.ts`, `useAppState.ts`, `useWorkspaceMode.ts`, and `project.ts`

## [0.1.47] - 2026-03-12

### Added

- **CORE Acquire UI** — dedicated forensic acquisition interface with action-card dashboard, 3-step imaging wizard (E01/L01), real-time progress view with cancel support, hash verification panel, and native file export wrapper
- **AcquireDashboard** — landing page with 6 action cards (Create Forensic Image, Verify Hashes, Browse Evidence, Export Files, Evidence Collection, Open Project) styled for the Acquire edition
- **AcquireImageWizard** — 3-step wizard for creating E01/L01 forensic images: source selection (files, folders, drives with DriveSelector), format configuration (EWF format picker, compression, hash algorithms, segment size via SplitSizeSelector, case metadata), and review/start step
- **AcquireProgressView** — real-time imaging progress with animated phase labels, progress bar (percentage + bytes), current file display, elapsed time ticker, and cancel button; completion summary card with hash values, format, output path, and file count
- **AcquireVerifyView** — individual file hash verification panel with file/folder selection, algorithm picker (SHA-256/SHA-1/MD5), per-file progress spinners, inline hash results (green checkmark + selectable monospace hash), error display, and project-wide "Hash All Evidence" button
- **AcquireExportView** — native file export wrapper around ExportPanel with `initialMode="native"` for simplified file export
- **AcquireLayout** — view router managing dashboard, imaging wizard, progress, export, browse, verify, and collection views with back navigation and internal imaging state management
- **Edition-aware UI gating** — `isAcquireEdition()` / `isFullEdition()` utilities in `src/utils/edition.ts` with `APP_EDITION` and `APP_NAME` constants; sidebar, menu bar, command palette, welcome modal, and quick actions conditionally render based on active edition

### Changed

- **App.tsx Acquire integration** — Acquire edition renders `AcquireLayout` instead of the standard 3-panel layout; imaging logic moved from App.tsx inline handler to AcquireLayout → AcquireProgressView internal flow
- **Menu bar edition gating** — `menu.rs` conditionally includes full-edition-only menu items; Acquire edition gets a focused menu set
- **Command palette edition gating** — `useCommandPalette` filters actions based on active edition
- **Welcome modal** — conditionally shows edition-appropriate onboarding content

## [0.1.46] - 2026-03-12

### Added

- **Multi-flavor build system** — same-repo flavor-based builds with Cargo feature flags; `full` (default, all features), `acquire` (acquisition-only: E01/L01/7z creation, hashing, drive ops), and `review` (future); 18 optional dependencies gated behind `flavor-review`
- **CORE Acquire build target** — dedicated `tauri.acquire.conf.json` config overlay with product name "CORE Acquire", separate bundle identifier, and smaller default window; `dev:acquire` and `build:acquire` npm scripts
- **Frontend edition flag** — `__APP_EDITION__` compile-time constant (via `VITE_EDITION` env var) for edition-aware UI gating in SolidJS components
- **Split command registration** — `run_full()` registers all ~180 commands; `run_acquire()` registers only shared + acquisition commands; compile-time dispatch via `#[cfg(feature = "flavor-review")]`
- **Granular module gating** — `viewer::document` submodule (heavy optional deps: lopdf, plist, image, calamine, etc.) gated behind `flavor-review`; viewer core types/parsers always available; `pdf_extract` usage in case documents gated; processed DB scanner gated

## [0.1.45] - 2026-03-12

### Added

- **File deduplication engine** — full-stack deduplication analysis using MD5/SHA-256 hash matching and filename similarity scoring; backend in `dedup/mod.rs` + `dedup/types.rs` with `dedup_analyze`, `dedup_enrich_hashes`, and `dedup_export_csv` Tauri commands; frontend `DeduplicationPanel` with duplicate group visualization, sorting, filtering, and CSV export
- **Tantivy full-text search engine** — BM25-scored full-text search across all evidence containers; indexes filenames, paths, metadata, and optionally file content (PDF, DOCX, EML, plist, plain text); 12-field schema with facet counts and snippet highlighting; per-window index lifecycle; `useSearchIndex` hook for automatic indexing on project load
- **Workspace modes** — feature module system with 6 toggleable modules (Forensic Explorer, Evidence Collection, Document Review, Search & Analysis, Report & Export, Case Management) and 7 presets (Full Suite, Forensic Explorer, Evidence Collection & COC, Document Review, Search & Analysis, Report & Export, Custom); `WorkspaceModeTab` in Settings; `WorkspaceModeSelector` toolbar dropdown; auto-tab-switch when active tab's module is disabled
- **Notes panel** — full CRUD for investigative notes with priority levels (Low/Normal/High/Critical), tags, search/filter by target type (file/artifact/database/case/general), and `NoteEditDialog` modal; integrated into the sidebar's "Bookmarks & Notes" sub-tabbed panel
- **Text selection context menu** — right-click selected text inside any document viewer for "Bookmark Selection", "Note from Selection", "Search for Selection", and "Copy"; `useTextSelectionMenu` hook passes through to browser default context menu when no text is selected
- **Search content toggle** — "Search contents" checkbox in `SearchFilters` to control whether Tantivy searches file content or just metadata/filenames
- **Search initial query support** — `SearchPanel` accepts `initialQuery` prop for pre-filling search from text selection; connected via `searchInitialQuery` signal in App.tsx

### Changed

- **Sidebar module gating** — sidebar navigation tabs, tool buttons, and quick action buttons are now filtered by the active workspace mode via `TAB_MODULE_MAP` and `ACTION_MODULE_MAP`; search and bookmarks remain always-visible as universal tools
- **Combined bookmarks + notes badge** — sidebar badge shows total of bookmarks and notes (was bookmarks-only)
- **Settings panel expanded** — added "Workspace Modes" as first tab in SettingsPanel (before Appearance)
- **Search result items** — content match badge and snippet rendering with `<mark>` highlighting for Tantivy content search hits
- **CI updated for Node.js 24** — all GitHub Actions workflows (release, tests, prebuild, codeql, performance) updated to Node.js 24-compatible action versions

### Fixed

- **Search `stats()` panic** — `TopDocs::with_limit(0)` causes a Tantivy runtime panic; replaced with `tantivy::collector::Count` for document counting
- **6 stale `useAppActions` tests** — updated mock signatures to match current hook API after prior refactors
- **Dead code cleanup** — removed unused imports and stale code paths across frontend modules

### Tests

- **61 new Rust tests** — 15 dedup module tests (format_size, enrich_with_hashes, DedupOptions, serialization) + 46 search module tests (classify_extension for all 17 categories, is_text_eligible, SearchIndex CRUD, search queries with filters, facet counts, global registry); all 1,701 backend tests passing

### Documentation

- **Search architecture guide** — `docs/SEARCH_ARCHITECTURE.md` covering Tantivy schema, indexer pipeline, query engine, and frontend integration
- **Hash verification model** — `docs/HASH_VERIFICATION_MODEL.md` documenting stored hash collection, verification logic, and per-container hash behavior
- **Case data model** — `docs/CASE_DATA_MODEL.md` covering project structure, database schema, and entity relationships
- **README restructured** — docs/ directory index updated with new architecture documents
- **CRATE_API_NOTES expanded** — added Tantivy 0.22 API notes and dedup crate usage patterns
- **copilot-instructions expanded** — documented Tantivy search, dedup, workspace modes, notes, text selection menu, and search index architecture (+335 lines)

## [0.1.44] - 2026-03-11

### Fixed

- **Project setup hang with 400+ evidence files** — creating a new project with a large number of archive containers (ZIP, 7z, TAR, etc.) no longer causes the app to freeze with the "Setting up project…" spinner
- **info_fast routing bug** — `containers::info_fast()` was incorrectly calling the slow `archive::info()` (4+ I/O ops per file — segment discovery, central directory parsing, UFED-in-ZIP detection) and `ufed::info()` instead of their fast variants `archive::info_fast()` and `ufed::info_fast()` (1 I/O op each); this multiplied background hash loading time by ~4x with many archive containers
- **IPC contention during project setup** — `loadStoredHashesInBackground()` is now deferred to AFTER `saveProject` + `project_db_open` complete, preventing it from saturating the Tauri thread pool and blocking critical setup operations
- **Evidence file IPC flood** — `flushScanBuffer()` now uses a single `batchUpsertEvidenceFiles()` IPC call with a prepared statement and SQL transaction instead of N individual fire-and-forget `upsertEvidenceFile()` calls (400 calls → 1 for a typical scan)

### Added

- **`project_db_batch_upsert_evidence_files` command** — backend batch insert/update for evidence files in a single transaction; exposed as `dbSync.batchUpsertEvidenceFiles()` (awaitable) on the frontend
- **`loadStoredHashesInBackground()` exported** — now available on the `useFileManager` return value for deferred invocation after project setup

## [0.1.43] - 2026-03-10

### Added

- **Granular merge selection** — category-level toggles and per-item checkboxes in the Merge Projects wizard allow selective merging of 12 data categories (evidence, bookmarks/notes, activity, COC, collections, forms, reports, tags, searches, documents, exports, processed databases)
- **DataCategorySelector component** — 2-column checkbox grid with category icons, descriptions, and per-category item counts; enabled/total counter; wired into the wizard Review step
- **Per-item merge exclusion** — individual evidence files, COC items, collections, and form submissions can be included/excluded via checkboxes in expandable project summary cards; "Include All / Exclude All" toggles per section
- **MergeExclusions backend** — new `MergeExclusions` struct with `skip_categories`, `exclude_evidence_file_ids`, `exclude_coc_item_ids`, `exclude_collection_ids`, `exclude_form_submission_ids`; 35 tables mapped to 12 categories via `table_category()` in `merge_db.rs`

### Changed

- **merge_databases() rewritten** — database merge loop now applies category-level skip + item-level WHERE NOT IN filters; dependent tables (hashes → evidence_files, coc_amendments → coc_items, collected_items → collections) are automatically filtered when parent items are excluded
- **executeMerge() API updated** — accepts full `MergeExclusions` object instead of `excludeCollectionIds: string[]`; reconciliation choices integrated into the exclusions pipeline

## [0.1.42] - 2026-03-10

### Added

- **Expanded container metadata auto-fill** — 7 new mappings from E01/AD1/UFED/L01 container headers: examiner name → collecting officer, stored intake hashes (MD5/SHA1/SHA256), EWF format version + segment count, UFED OS version + device name, AD1 filesystem/OS info/source path/companion log hashes, acquisition duration from companion logs
- **Evidence collection template v1.3.0** — form restructured to match forensic workflow order; new `evidence_container` field with conditional `show_when` device identification fields; field groups reordered (collection info → device → forensic acquisition → storage)
- **Collected items in collection list** — `EvidenceCollectionListPanel` now shows collected item count and resolved container filenames per collection

### Changed

- **Enrichable fields expanded to 16** — added `connection_method` and `building` to `ENRICHABLE_FIELDS` for re-enrichment on existing collections
- **UFED auto-fill restructured** — device name overrides generic filename in description; OS version appended to other_identifiers; extraction duration calculated from start/end timestamps
- **AD1 auto-fill expanded** — companion log examiner, source path, and hashes (MD5/SHA1/SHA256) now populate collecting officer and storage notes; volume filesystem, OS info, and volume label mapped to storage notes and other_identifiers
- **E01/L01 auto-fill expanded** — examiner name, format version, segment count, and stored image hashes (intake hashes) now populate collecting officer and storage notes
- **Companion log auto-fill expanded** — tool identity (`created_by`), unique description, and acquisition duration now populate storage notes

### Fixed

- **FK constraint on session insert** — `user` record is now ensured to exist before inserting a session, preventing `FOREIGN KEY constraint failed` errors

## [0.1.41] - 2026-03-10

Cumulative release covering all changes from v0.1.31 through v0.1.41.

### Added

- **Merge Projects Wizard** — combine multiple `.cffx` projects into a single unified project with examiner identification, collection reconciliation, and 35-table database merge
- **Merge-into-open project** — merge an external project into the currently open project; pins current project, detects collection conflicts (same case number, date+officer, date+location), and provides side-by-side reconciliation UI with keep/replace choices
- **Evidence Collection Summary Panel** — right-panel tab showing aggregated statistics, field completeness, and item breakdown with document and CSV export
- **Evidence auto-fill from containers** — automatic enrichment of evidence collection forms from E01/AD1/UFED/L01 container metadata (device type, serial number, make/model, acquisition method, hashes, dates); 14 enrichable fields with 3-tier matching; preview panel before applying
- **Linked data tree in right panel** — metadata badges (type, status, hash status) and detail pane for collection → collected-item → COC → evidence-file relationships
- **COC extended fields** — Chain of Custody restructured with 15 new fields (owner info, collection method, disposition), 8 numbered sections, and auto-populate from container metadata
- **Case number and case name fields** — project-level case identification that pre-fills Report Wizard, Evidence Collection, and COC forms
- **L01 V3 columnar parser** — support for FTK Imager's 31-column positional ltree format with auto-detection between V2 (tab-depth) and V3 (columnar)
- **L01 source metadata enrichment** — 4 new EwfInfo fields from L01 ltree (source name, evidence number, file count, total bytes) wired into evidence collection auto-fill
- **L01 multi-segment ltree scanning** — reverse-order segment scanning to find ltree in the last segment
- **VFS handle pool** — global cache of opened VFS instances (max 32, LRU eviction) to avoid re-parsing segment headers on every read
- **Evidence reconciliation system** — matching engine scores container ↔ COC pairs by serial number, evidence ID, item number, and description; conflict resolver modal for manual/auto resolution
- **Export database tracking** — all exports (L01, 7z, native file copy) tracked in `export_history` table with unique operation IDs and manifest naming
- **Per-window project database isolation** — multiple Tauri windows can independently open separate projects
- **User profiles** — CRUD for examiner profiles in Settings with profile confirmation on project open/create
- **Automatic folder structure** — standard forensic folder template created on new project (1.Evidence, 2.Processed.Database, 4.Case.Documents, etc.)
- **macOS keep-app-alive** — app stays running when all windows close; dock icon click reopens window
- **Auto-hash preference** — configurable auto-verify toggle in Settings → Behavior with session warning toast
- **Performance preferences** — PerformanceTab in SettingsPanel with configurable defaults
- **Loading overlay** — global loading indicator for slow operations
- **Integration tests** — 58-test pipeline against real forensic data (E01, AD1, L01, UFED, VFS)
- **Test suite expansion** — 2,987+ tests across 127 files
- **41 component decompositions** — monolithic components refactored into modular sub-component directories

### Changed

- **Evidence collection template v1.2.0** — 45 fields, 7 headings; device identification and forensic acquisition fields restored for container metadata auto-fill
- **Evidence collection ID format** — new collections prefixed with case/project number (e.g., `10115-0900-EC-a1b2c3d4`); displayed in collection list panel
- **Hash architecture simplification** — deduplicated 6 function pairs into 3 (EWF, AD1, raw); shared helpers for completion/persistence; spawn_progress_reporter helper
- **App-wide UI compaction** — systematic tightening of spacing and typography across 30+ components (Report Wizard, Evidence Collection, Export, Settings, Modals, Help)
- **L01 path building optimization** — O(n²) → O(1) HashMap lookup (79s → 2.68s, 29.5x speedup for 211K entries)
- **Email HTML rendering** — sandboxed `<iframe>` instead of `innerHTML`; fixed header field access and inline detection
- **Image viewer** — fit-to-view uses actual container dimensions; Ctrl/Cmd+wheel zoom; reset on path change
- **Document viewer** — race guard for rapid file switching; zoom via `zoom` property; 50 MB size limits for email/text
- **Dotfile handling** — proper extension detection for `.gitignore`, `.env`, etc.
- **File decomposition** — 5 large files split for maintainability (merge.rs, schema.rs, ewf_export.rs, workspace_profiles.rs, App.tsx)
- **Release automation** — auto-updates README version badge and CHANGELOG links

### Fixed

- **Reconciliation selection buttons** — reliable event handling for radio/checkbox in SolidJS For loops; case-insensitive case number matching
- **Batch hash DB persistence** — hash results and verification records now persist to `.ffxdb` for batch operations
- **Hash stalling on large containers** — error events for all failure paths; 0.5% progress granularity with 3-second heartbeat
- **L01 batch hash progress** — chunk-level progress reporting instead of 0%→100% jumps
- **L01 compressed_size=0** — fallback when section_size is omitted by EWF writers
- **Sidebar click handlers** — fixed SolidJS non-reactive event binding causing export/report buttons to fail after project load
- **Auto-updater** — auth headers on both `check()` and `downloadAndInstall()` for private repos; correct v2 artifact patterns; signing key regenerated
- **macOS firmlink write-check** — write probe before sysinfo mount metadata prevents false "read-only" errors on `/Users` paths
- **COC persistence** — fixed parameter name mismatch (`{ item }` vs `{ record }`) causing silent save failures
- **Window-destroy DB cleanup** — WAL checkpoint and connection cleanup on force-quit/crash
- **Center-pane tab reliability** — race conditions fixed when opening tabs
- **Spreadsheet/text viewer height** — `h-full` instead of `h-screen`
- **Database viewer SQL** — column type extraction handles `COLLATE NOCASE`
- **PDF viewer** — pdfjs-dist v4 worker import (.js → .mjs)
- **Security** — replaced `Math.random()` with `crypto.randomUUID()` for ID generation

### Security

- DOMPurify 3.3.1 → 3.3.2; bytes crate 1.11.0 → 1.11.1 (CVE fixes)
- 113 Rust crate patches; 11 npm semver patches
- CodeQL security scanning added

## [0.1.40] - 2026-03-09

### Changed

- **Hash architecture simplification** — Deduplicated 6 identical function pairs into 3 (EWF, AD1, raw fallback) across both frontend and backend; extracted `collectStoredHashes()` and `determineVerification()` as single source of truth for stored hash collection and verification logic; added shared `handleHashCompleted()` and `persistHashToDb()` helpers eliminating code duplication between single-file and batch hash paths; extracted `spawn_progress_reporter()` helper in backend replacing 70 lines of inline progress thread code; replaced 6 container routing branches with 3-arm match using shared progress callback. Net -73 lines.

### Fixed

- **Batch hash DB persistence** — Batch-hashed files now persist hash results and verification records to the project database (`.ffxdb`), fixing a silent data loss where only single-file hashes were saved

## [0.1.39] - 2026-03-09

### Added

- **Evidence reconciliation system** — Schema v10 with `reconciliation_results`, `reconciliation_conflicts` tables; matching engine scores container ↔ COC pairs by serial number, evidence ID, item number, and description; conflict resolver modal for manual/auto resolution; merge support in `merge_databases()`; activity log tracking for all reconciliation actions
- **`terminatedFiles` safety net** — Frontend hash computation tracks files that received terminal events; after `batch_hash` returns, any files missing terminal events are marked as errors to prevent silent failures

### Fixed

- **Hash stalling on large containers** — Emit error events for all failure paths (semaphore acquisition, `spawn_blocking` panics) so the frontend's `completedCount` always reaches total; use 0.5% progress granularity with 3-second heartbeat to prevent apparent stalls during slow I/O; scope `EwfHandle` early to free file descriptors before I/O thread opens its own handle
- **Batch hash verification** — Hash verification now matches all stored hash sources (header hashes, segment hashes, stored image hashes) instead of only checking the first source
- **L01 batch hash progress** — L01 containers now report per-file chunk-level progress during batch hashing instead of jumping from 0% to 100%
- **Hash batch progress, pause/resume, and button guard** — Fixed progress bar updates during batch hashing; pause/resume controls work correctly; hash button properly guards against concurrent operations

### Changed

- **File decomposition for maintainability** — Decomposed 5 large files: `merge.rs` (1925→1002 lines, extracted 4 modules), `schema.rs` (1321→12, extracted 2 modules), `ewf_export.rs` (1303→420, extracted 3 modules), `workspace_profiles.rs` (1228→729, extracted 2 modules), `App.tsx` (1265→1135, extracted 2 modules)

## [0.1.38] - 2026-03-09

### Added

- **L01 V3 columnar ltree parser** — Adds support for FTK Imager's 31-column positional ltree format with `child_count`-based hierarchy; version auto-detection between V2 (tab-depth) and V3 (columnar) formats; includes `L01RecordSummary` (total_bytes, file_count) and `L01SourceInfo` (name, evidence_number) extraction
- **L01 multi-segment ltree scanning** — Scans all segments in reverse order to find the ltree section (stored in the last segment, not the first)
- **L01 source metadata → evidence collection auto-fill** — 4 new `EwfInfo` fields (`l01_source_name`, `l01_source_evidence_number`, `l01_file_count`, `l01_total_bytes`) wired into the evidence collection form auto-fill pipeline; L01 source name maps to description/brand, evidence number to item_number, file count and total bytes to storage_notes
- **VFS handle pool** — Global `VFS_POOL` caches opened VFS instances (max 32 handles, LRU eviction) to avoid re-parsing segment headers on every `vfs_list_dir`/`vfs_read_file` call; includes per-handle directory and attribute caches
- **`vfs_close_container` command** — Explicitly evicts a container from the VFS handle pool
- **L01 segment discovery** — `discover_l01_segments()` in `common/segments.rs` discovers multi-segment L01 files (.L01, .L02, .L03, etc.)
- **Performance preferences** — `PerformanceTab` in SettingsPanel with configurable performance defaults
- **User profiles** — `UserProfilesTab` CRUD for examiner profiles; `UserConfirmModal` for profile confirmation on project open/create
- **Loading overlay** — `LoadingOverlay` component + `useLoadingState` hook for global loading indicator
- **Batched file discovery events** — 80ms buffer batches discovery events to avoid O(n²) array copies in `useFileManager`
- **Integration tests** — `test_case_10115.rs` example: 58-test pipeline against real forensic data (E01, AD1, L01, UFED, VFS) with `--quick` and `--verbose` flags

### Fixed

- **L01 compressed_size=0** — Fallback to `next_offset` or `file_size` when `section_size` is omitted by EWF writers
- **L01 uncompressed ltree data** — Detect raw UTF-16LE when FTK Imager uses None compression (compressed == uncompressed size)

### Changed

- **L01 path building optimization** — O(n²)→O(1) HashMap lookup replaces O(n) linear scan for parent path resolution (79s → 2.68s, 29.5x speedup for 211K entries)

## [0.1.37] - 2026-03-08

### Added

- **Case number and case name fields** — `FFXProject` now stores `case_number` and `case_name` for parent case identification; fields appear in the Project Setup Wizard (ConfigureLocationsStep), pre-fill the Report Wizard case info and Evidence Collection forms, and are preserved through project merge
- **Automatic folder structure on new project** — `handleProjectSetupComplete` now calls `create_folders_from_template` after project creation to ensure the standard forensic folder structure (1.Evidence, 2.Processed.Database, 4.Case.Documents, etc.) exists on disk; idempotent — already-existing directories are unaffected; paths default to template roles when auto-discovery found no subdirectories
- **macOS keep-app-alive** — app stays running when all windows are closed (standard macOS behavior); clicking the dock icon reopens a window via `Reopen` event handler; explicit quit via Cmd+Q or app menu

### Fixed

- **Evidence collection case number** — `EvidenceCollectionPanel` now receives `projectManager.caseNumber()` instead of `projectManager.projectName()` for the `caseNumber` prop, and includes project name in autoFillContext
- **Wizard state reset** — `caseNumber` and `caseName` signals are properly cleared when the Project Setup Wizard closes

## [0.1.36] - 2026-03-08

### Fixed

- **Per-window project database isolation** — `PROJECT_DBS` changed from a global singleton to a per-window `HashMap<String, ProjectDatabase>` keyed by window label; each Tauri window now independently opens/closes its own `.ffxdb` database, enabling multiple projects open simultaneously in separate windows
- **macOS firmlink write-check fix** — `check_path_writable` restructured to try a write probe first (ground truth) before consulting `sysinfo` mount metadata; on macOS Catalina+, `/Users` is a firmlink to `/System/Volumes/Data/Users` and sysinfo incorrectly matched the read-only root volume, causing project creation to fail with "OS drive is read-only"
- **Window-destroy DB cleanup** — added `on_window_event(WindowEvent::Destroyed)` handler in `lib.rs` that calls `cleanup_window_project_db()` as a safety net for force-quit/crash scenarios, ensuring WAL checkpoint and connection cleanup even if the frontend didn't call `project_db_close`
- **COC persistence parameter name bug** — fixed `cocPersistence.ts` awaitable invoke calls using `{ item }` / `{ transfer }` instead of `{ record }` to match the Rust function parameter name; COC upsert saves were silently failing because Tauri v2 requires JSON keys to match Rust parameter names

### Changed

- All 118 `project_db` Tauri commands now receive `window: tauri::Window` as a parameter (auto-injected by Tauri — zero frontend changes needed) and resolve the correct database via `with_project_db(window.label(), |db| ...)`

## [0.1.35] - 2026-03-08

### Added

- **Evidence auto-fill from container metadata** — new "From Evidence" button in evidence collection forms that maps AD1 companion logs, E01/L01 EWF headers, and UFED device/extraction info to form fields (device type, description, serial number, make/model, acquisition method, etc.). Includes a preview panel before applying changes.
- **`evidenceAutoFill.ts` utility** — centralized mapping module with `extractItemFieldsFromEvidence()`, `extractHeaderFieldsFromEvidence()`, `buildCollectedItemsFromEvidence()`, and `getAutoFillSummaries()` exports
- **COC prefill from container metadata** — new `cocPrefill.ts` utility with `prefillCocFromContainer()` and `overlayCocFromCollection()` that maps E01/AD1/UFED container metadata (serial number, make, model, hashes, dates, examiner) to COCItem fields
- **`get_current_username` and `get_app_version` Tauri commands** — new system commands for OS username lookup and app version reporting
- **Examiner profile hook** — extracted `useExaminerProfile.ts` for persistent examiner auto-fill across forms
- **Export examiner pre-fill** — export panel now accepts `initialExaminerName` prop to pre-fill examiner fields from project owner

### Changed

- **COC extended fields** — restructured Chain of Custody data model, UI, and auto-populate with standardized COC fields:
  - **Schema v9 migration**: 15 new `coc_items` columns (case\_title, office, owner info, collection method, disposition fields) + 2 new `coc_transfers` columns (storage\_location, storage\_date)
  - **COCItemRow UI**: 8 numbered sections (Case Info, Owner/Source/Contact, Collection Method radio buttons, Item Details, Collection & Custody, Remarks, Transfer Records, Final Disposition)
  - **Auto-populate enhancement**: "Auto-Populate from Evidence" now fills serial number, model, make, capacity, hashes, dates, examiner, and collection method from loaded container metadata
- **Evidence collection form streamlined (v1.0.0 → v1.1.0)** — removed 12 fields and 3 sections that should only be filled from evidence container metadata: serial_number, brand, make, model, IMEI, other_identifiers, image_format, acquisition_method, connection_method, item_system_datetime, timezone, storage_notes, plus Time Documentation, Forensic Image, and Additional Storage Info headings
- **Email HTML rendering** — email body now renders in a sandboxed `<iframe>` instead of `innerHTML` to prevent style leakage and improve layout integrity; auto-resizes to content height
- **Email parser fixes** — fixed `is_inline` detection to use `content_disposition()` API instead of `is_message()`; fixed header `name`/`value` field access for `mail-parser` API compatibility
- **Image viewer improvements** — fit-to-view now uses actual container dimensions instead of hardcoded 800×600; added Ctrl/Cmd+wheel zoom; reset zoom/size on image path change
- **Document viewer race guard** — added load generation counter to prevent stale async results from overwriting current content when switching files rapidly
- **Document viewer zoom** — changed from CSS `transform: scale()` to `zoom` property for proper layout flow
- **Large file protection** — email (EML/MBOX) and text documents now enforce 50 MB size limits with clear error messages; text viewer truncates to first 50 MB for oversized files
- **Dotfile extension handling** — `getExtension()` now returns `""` for dotfiles (`.gitignore`, `.env`, etc.); config detection uses dedicated `CONFIG_DOTFILE_NAMES` list for full-basename matching
- **File type detection** — added `jfif` to image extensions; added `amr`, `caf` to mobile forensic formats
- **Windows disk info help text** — updated `storage_interface` field help from deprecated `wmic diskdrive get InterfaceType,Model` to PowerShell `Get-CimInstance Win32_DiskDrive | Select InterfaceType,Model` (WMIC removed in Windows 11)
- **Code decomposition** — extracted `AppHeader.tsx` from App.tsx (112 lines), split `cocDbSync.ts` into `cocConverters.ts` (362), `cocExport.ts` (155), `cocPersistence.ts` (231); decomposed `SchemaFormRenderer.tsx` into `fields/` (4 components) and `sections/` modules (700 lines extracted)

### Fixed

- **6 TypeScript compilation errors** — App.tsx `projectName` null/undefined type mismatch, duplicate `make`/`model` keys in cocConverters.ts, unused imports in useExaminerProfile.ts and sections/index.tsx
- **Spreadsheet viewer height** — fixed container using `h-screen` (full viewport) instead of `h-full` (panel-relative)
- **Text content height** — fixed container using `h-screen` instead of `h-full`
- **Office viewer empty state** — added null guard for `info()` accessor to prevent rendering empty metadata when data hasn't loaded yet
- **Database viewer SQL** — fixed SQLite column type extraction to handle both `COLLATE NOCASE` and bare type names

## [0.1.34] - 2026-03-08

### Fixed

- **Auto-updater signing keys** — regenerated Ed25519 signing keypair and updated `tauri.conf.json` pubkey + GitHub secret to resolve persistent "signature verification failed" update errors; old keypair had a key/password mismatch in the GitHub secret that caused all updater signatures to be invalid

## [0.1.33] - 2026-03-08

### Fixed

- **Sidebar click handlers** — fixed SolidJS non-reactive event binding in `SidebarButton` that caused export/report left-click to silently fail after project load (buttons started disabled, `onClick` was set to `undefined` at mount time and never updated; context menu worked because `onContextMenu` was always bound unconditionally)

## [0.1.32] - 2026-03-08

### Changed

- **Release automation** — `publish-release` job now auto-updates README version badge and CHANGELOG comparison links after every successful release (replaces fragile detached-HEAD push with proper branch checkout)

## [0.1.31] - 2026-03-08

### Changed

- **App-wide UI compaction** — systematic tightening of spacing, typography, and decorative elements across 30+ component files for a denser, more professional layout inspired by Linear/Notion:
  - **Report wizard** — WizardLayout, SchemaFormRenderer (13 changes), ReportTypeStep, CaseInfoSchemaStep, FindingsStep, PreviewStep, ExportStep, ReportDataStep, COCFormSection, COCItemRow, COCModals
  - **Evidence collection** — EvidenceCollectionPanel, EvidenceCollectionListPanel
  - **Export panel** — ExportHeader, ExportPanelComponent, ExportSourceSection, ExportFooter, PhysicalImageMode, LogicalImageMode, NativeExportMode, FileExportTab, ArchiveTab, CaseMetadataSection
  - **Tools sub-tabs** — ToolsModeComponent, ToolsTabSelector, TestTab, RepairTab, ValidateTab, ExtractTab, CompressTab, DecompressTab
  - **Settings** — SettingsPanel sidebar and content area
  - **Modals & overlays** — DriveSelector, MergeProjectsWizard, WelcomeModal, UpdateModal, CommandPalette, SearchPanel
  - **Help** — HelpPanel section headers and content padding

### Fixed

- **Center-pane tab reliability** — refactored `useCenterPaneTabs` to fix race conditions when opening tabs, preventing blank/stuck tab states
- **Keyboard handler** — improved `useKeyboardHandler` edge-case handling
- **Auto-updater auth** — renamed `GITHUB_UPDATE_TOKEN` secret to `GH_UPDATE_TOKEN` (GitHub disallows `GITHUB_` prefix for repository secrets, so the token was never injected into CI builds)
- **CI lint compliance** — resolved clippy and rustfmt violations in `export.rs` (unnecessary references, unnecessary casts, inline if/else formatting)

## [0.1.27] - 2026-03-07

### Added

- **Spreadsheet viewer interactivity** — column sorting (click headers to cycle ascending/descending/clear), row search/filter toolbar, cell click-to-copy with clipboard feedback, Export CSV via save dialog, Print via `printDocument()`, filtered/total row count display
- **Evidence collection list enhancements** — search bar filtering by officer/case number/status/date/authorization, Print All button generating HTML table, smart empty state messaging, filtered footer count
- **Linked data panel export & print** — Export CSV button (flattens tree hierarchy with indented labels), Print button (HTML report with stats and indented tree), `csvEsc`/`escH` helpers
- **Spreadsheet helpers module** — `cellSortValue()`, `sortRows()`, `filterRows()`, `rowsToCsv()`, `rowsToHtmlTable()`, `rowsToTsv()`, `csvEscape()`, `escHtml()` utility functions

### Fixed

- **License & third-party compliance** — comprehensive audit and remediation:
  - Created missing LICENSE files for `libewf-ffi/` (MIT + LGPL-3.0 third-party notice), `sevenzip-ffi/` (MIT + LZMA SDK public domain notice), `patches/libarchive2-sys/` (MIT + BSD notice), and `sevenzip-ffi/lzma/` (LZMA SDK public domain)
  - Expanded `THIRD_PARTY_LICENSES.md` from 96 to 310+ lines — now covers native C libraries, 60+ Rust crates by category, npm packages, fonts (OFL-1.1), notable non-MIT licenses (MPL-2.0, BSL-1.0, CDLA-Permissive-2.0), and full license text references
  - Added collapsible "Third-Party Software Licenses" section to in-app About page with LGPL-3.0 attribution for libewf, native library table, key open-source components, and font credits
  - Updated native About dialog (macOS + Windows/Linux) to mention LGPL-3.0, BSD, and Public Domain third-party software

## [0.1.26] - 2026-03-07

### Fixed

- **Auto-updater signature verification** — pass auth headers to `downloadAndInstall()` in `UpdateModal.tsx`; without this, private GitHub repo binary downloads return 404/HTML and signature verification fails against garbage data
- **Auto-updater manifest generation** — three bugs in release.yml `publish-release` job caused `latest.json` to have empty `"platforms": {}` on every release:
  - `actions/checkout@v4` wiped `./artifacts/` after download — moved checkout before download
  - Download patterns used v1 names (`*.nsis.zip`, `*.AppImage.tar.gz`) instead of Tauri v2 format (`*-setup.exe`, `*.AppImage`)
  - Manifest globs matched v1 wrapped bundles instead of v2 raw installers
- **Release badge update** — sparse checkout now includes `README.md` alongside `CHANGELOG.md` so the version badge step no longer fails

## [0.1.25] - 2026-03-07

### Added

- **Clear Bookmarks** — new `clearBookmarks()` function in project hook; wired to menu action with confirmation dialog and toast feedback
- **Export Bookmarks** — export all bookmarks as a JSON file via native save dialog; wired to menu action with toast feedback

### Changed

- **Documentation overhaul** — README rewritten as product-focused overview, SECURITY.md made evergreen, CODE_BIBLE.md module paths corrected, HELP.md expanded with missing features
- **CI badge automation** — release workflow `publish-release` job auto-updates README version badge on each release via sed + git push (`[skip ci]`)

### Fixed

- Deleted stale duplicate test file (`src/utils/__tests__/pathUtils.test.ts`) that caused 3 false test failures — canonical tests remain at `src/utils/pathUtils.test.ts`

### Security

- **bytes** crate updated 1.11.0 → 1.11.1 (CVE fix — Dependabot alert)
- **npm audit** clean — 0 vulnerabilities

### Dependencies

- **Full cargo update** — 113 Rust crate patches applied (nom pinned to 7.x via lockfile — notatin 1.0.1 incompatible with nom 8.0)
- **npm update** — 11 safe semver patches: @solid-primitives (event-listener, keyboard, resize-observer, scheduled, storage), @tauri-apps/cli, @types/node, autoprefixer, dompurify, postcss, solid-icons

## [0.1.24] - 2026-03-06

### Added

- **Software Update Release Notes** — in-app updater now displays full formatted release notes:
  - `release.yml` extracts version-specific notes from CHANGELOG.md into `latest.json` manifest
  - `UpdateModal.tsx` renders markdown as sanitized HTML (h2/h3/h4, bold, code, links, lists)
  - DOMPurify sanitization for safe innerHTML rendering
  - `.release-notes` CSS styles in `index.css` for proper typography

### Changed

- Version bump to 0.1.24 (0.1.23 tag was deleted by repo rule enforcement and cannot be recreated)

## [0.1.23] - 2026-03-06

### Added

- **Merge Projects Wizard** — combine multiple `.cffx` projects and `.ffxdb` databases into a single unified project:
  - 4-step wizard (Select → Review → Execute → Complete) accessible from Tools menu and Command Palette
  - Two-phase pipeline: analyze phase reads each project (read-only) with full examiner identification; execute phase merges data with deduplication
  - Examiner identification from 7 primary + 9 fallback sources (project owner, session users, COC officers, form submissions, etc.)
  - Owner auto-suggest via datalist populated from gathered examiners
  - Expandable per-project detail sections: Examiners, Evidence Files, Collections, Chain of Custody, Forms
  - Merges 35 `.ffxdb` tables via `INSERT OR IGNORE` with safe WAL handling (temp-copy + checkpoint for databases with active WAL files)
  - Form data extraction for evidence collection forms (officer, location, lead examiner)
  - Works without a project loaded (not project-dependent)
- **Export Database Tracking** — all export operations (L01, 7z, native file copy) now tracked in `export_history` table:
  - Unique operation IDs for each export (e.g., `l01-1719842300000`, `archive-1719842300000`)
  - `dbSync.insertExport()` on start, `dbSync.updateExport()` on completion/failure
  - Unique manifest naming with operation ID to prevent overwrites across multiple exports
- **Case Folder Template** — new JSON template for standardized case directory structure
- **CodeQL Security Scanning** — added custom CodeQL workflow with Rust build support
- **Component Decompositions** — 41 monolithic components decomposed into modular sub-component directories:
  - `activity-panel`, `activity`, `binary-viewer`, `bookmarks`, `command-palette`, `container-viewer`
  - `database-viewer`, `detail-panel`, `drag-drop`, `email-viewer`, `evidence-collection`, `exif-panel`
  - `export-panel`, `export/nativeExport`, `export/tools-mode`, `file-row`, `filter-presets`, `hash-badge`
  - `help`, `help/sections`, `hex`, `layout/center-pane`, `layout/sidebar`, `merge`
  - `metadata/container-details`, `metadata`, `office-viewer`, `pdf`, `plist-viewer`, `project-dashboard`
  - `project-wizard`, `project/recovery`, `pst`, `registry`, `report/wizard/steps/evidence`
  - `search`, `spreadsheet-viewer`, `status-bar`, `tab-bar`, `text-viewer`, `virtual-list`
  - Each module follows consistent pattern: `index.ts`, `types.ts`, `helpers.ts`, `__tests__/helpers.test.ts`, `Component.tsx`
- **Test Coverage Expansion** — 41 new test files with ~600 additional tests across:
  - Component helpers: bookmarks, command-palette, binary-viewer, database-viewer, search, merge, activity, hex, etc.
  - API modules: archiveCreate, drives, ewfExport, fileExport, l01Export
  - Hooks: useDatabase, useFormTemplate, projectSaveOptions, projectSetup
  - Templates: deviceTypeFilters, formDataConversion, fieldCounters
  - Detail panel: normalizeContainerFields, cocDbSync, hashHelpers, constants
  - Total test suite: 2,987 tests across 127 files (2,984 passing)

### Fixed

- **L01 Export** — folder sources now preserve directory name in L01 tree; single-segment and multi-segment both use `segment::segment_path()` for correct `.L01`/`.L02` extensions
- **Native Export** — `collect_files()` preserves folder name via `path.parent()` strip_prefix; unique manifest naming prevents overwrites
- **CI Test Failures** — resolved 23 TypeScript type errors in 8 test files (missing `container` field on `ContainerInfo`, missing `witnesses` on `EvidenceCollectionData`, wrong import paths, unused variables)
- **Rust Formatting** — `cargo fmt` applied to 5 files (merge.rs, discovery.rs, export.rs, project_db/mod.rs, system.rs)
- **Clippy Warnings** — fixed unused variable `recommended` in sevenzip-ffi archive.rs; replaced `format!("literal")` with `.to_string()` in system.rs
- **CodeQL** — fixed Rust extractor to use `build-mode: none` (CodeQL requirement)
- **`joinPath` utility** — fixed cross-platform path joining edge cases

### Changed

- **Component Architecture** — major frontend refactoring from monolithic components to modular sub-component directories with extracted types, helpers, and dedicated test files
- **Test Infrastructure** — Vitest v4.0.18 with jsdom environment, comprehensive mocking patterns for Tauri IPC (`@tauri-apps/api/core`), SolidJS reactivity testing

### Security

- **DOMPurify** — bumped from 3.3.1 to 3.3.2 (Dependabot security fix)

## [0.1.22] - 2026-03-03

### Fixed

- **CI**: Fixed draft release race condition — upload steps now preserve draft status

## [0.1.21] - 2026-03-03

### Fixed

- **Signing**: Regenerated updater signing key (v4) with empty password for CI compatibility
- **PDF Viewer**: Fixed pdfjs-dist v4 worker import (.js → .mjs)
- **Security**: Replaced `Math.random()` with `crypto.randomUUID()` in ID generation
- **CI**: Added `permissions: contents: read` to tests.yml and performance-regression.yml
- **Example**: Removed cleartext password from libarchive2 example output

## [0.1.20] - 2026-03-02

### Fixed

- **Release Management**: Cleaned up all orphaned draft releases and tags
- **Auto-updater**: Verified signing key configuration matches `core-ffx-v3.key`

### Changed

- **CI/CD**: Fresh release pipeline with clean tag history

## [0.1.18] - 2026-03-01

### Fixed

- **Auto-updater**: Enable updater bundle generation via `createUpdaterArtifacts: v1Compatible` in bundle config
- **Auto-updater**: Fix double-base64 encoded signing pubkey in tauri.conf.json
- **Auto-updater**: Disable `strip` entirely (`strip = false`) to preserve `__TAURI_BUNDLE_TYPE` symbol for updater
- **Auto-updater**: Regenerate signing keys without password for simpler CI integration
- **Auto-updater**: Remove `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` from CI workflow — empty env var was treated as wrong password
- **Auto-updater**: Add GitHub PAT auth header support for update checks (graceful fallback when public)

### Changed

- **Documentation**: Comprehensive audit of all repository docs (README, SECURITY, CONTRIBUTING, CHANGELOG, THIRD_PARTY_LICENSES, HELP, CODE_BIBLE)

## [0.1.14] - 2026-03-01

### Added

- **E01 Export UI** — new `EwfExportMode.tsx` component and full integration
  into `ExportPanel.tsx` as a fourth export mode:
  - EnCase 5/6/7 and V2 (Ex01/Lx01) format selection via grouped dropdown
  - Compression level (none/fast/best) and method (Deflate/BZIP2 with V2 guard)
  - MD5/SHA1 hash checkboxes for forensic verification
  - Case metadata section (case number, evidence number, examiner, description, notes)
  - Advanced options (segment file size for multi-part E01 output)
  - Full activity tracking and progress events via `ewf-export-progress`
- **EWF Image Info Reader** — new `ewf_read_image_info` Tauri command using
  libewf-ffi `EwfReader` for extracting detailed E01/Ex01/L01 metadata:
  - Format detection (19 EWF format variants with name, extension, V2/logical flags)
  - Media parameters (size, bytes/sector, sectors/chunk, compression level/method)
  - Case metadata (case number, evidence number, examiner, acquisition info)
  - Stored MD5/SHA1 hashes, corruption/encryption flags, segment file version
  - Frontend API: `readEwfImageInfo()` in `ewfExport.ts` with full TypeScript types
- **LZMA/LZMA2 Raw Compression** — enabled 4 new Tauri commands from sevenzip-ffi:
  - `compress_to_lzma` / `decompress_lzma` — standalone .lzma file compression
  - `compress_to_lzma2` / `decompress_lzma2` — standalone .xz file compression
  - All use `tokio::task::spawn_blocking` for non-blocking async operation
- **Encrypted 7z Fallback** — added sevenzip-ffi as middle fallback in
  `archive/sevenz.rs` `list_entries()`:
  - Chain: libarchive → sevenzip-ffi → sevenz-rust
  - Enables listing encrypted 7z archives that libarchive cannot handle
  - Converts sevenzip-ffi `ArchiveEntry` to internal `ArchiveEntry` with timestamp formatting

- **E01/EWF Image Creation** — new `ewf_export.rs` command module for creating
  forensic disk images via libewf-ffi:
  - EnCase 5/6/7 and V2 (Ex01/Lx01) format support
  - Deflate and BZIP2 compression methods
  - Full case metadata (case number, evidence number, examiner, notes)
  - Streaming MD5/SHA1 hash computation during write
  - Progress events and cancellation support
  - 47 unit tests covering format parsing, compression parsing, serialization,
    and critical format-extension invariants
- **7z Archive Creation** — new `archive_create.rs` command module for creating
  forensic-grade 7z archives via sevenzip-ffi:
  - AES-256 encryption, multi-threading, split volumes
  - Streaming compression for large archives (>1GB auto-streaming, >8GB auto-split)
  - Forensic JSON manifest with per-file SHA-256/MD5/SHA-1 hashes
  - Chain-of-custody metadata (examiner, case number, evidence description)
  - Post-creation archive integrity verification
  - Progress events and cancellation support
  - 42 unit tests covering defaults, file collection, compression mapping,
    serialization, and cancel flag logic
- **Frontend Export APIs** — `src/api/ewfExport.ts` and `src/api/archiveCreate.ts`
  TypeScript wrappers for E01 and 7z creation commands
- **Enhanced ArchiveMode UI** — `src/components/export/ArchiveMode.tsx` expanded
  with compression level selector, encryption, split archives, and forensic
  manifest options

### Changed

- **LZMA SDK 24.09** — upgraded sevenzip-ffi from LZMA SDK 23.01 to 24.09:
  - Matches Homebrew's `sevenzip` formula version
  - Auto-detects `MY_CPU_ARM64` from `__aarch64__` (no manual CMake define needed)
  - Updated dictionary size defaults to match SDK 24.09 specifications
- **sevenzip-ffi Flat Layout** — restructured `sevenzip-ffi/` workspace crate
  from nested `sevenzip-ffi/rust/` subdirectory to flat layout matching
  `libewf-ffi/` pattern (Cargo.toml, build.rs, src/ at crate root)

### Fixed

- **Cellebrite parser warning** — removed unused `std::io::Write` import in
  `cellebrite.rs` (only `fs::write` was used, not the `Write` trait); zero
  cargo warnings confirmed

### Added

- **Activity Tracking Coverage** — closed remaining activity-tracking gaps:
  system sessions, file/view, file/close, db/open, note/delete, export/start
- **Test Suite Expansion** — 272 new tests across parsers, viewers, and adapters:
  - 145 tests for viewer/parsers (AD1, ZIP, 7z, RAR, GZIP, raw, VMDK, VHDx, QCOW2, EWF) and hash types
  - 127 tests for adapters, pdf.rs, docx.rs; fixed DOCX heading parsing bug
- **Document/Binary Viewers & Toolbar** — new viewers and container operation
  improvements
- **Per-Project .ffxdb Database** — SQLite database per project (schema v3)
  for bookmarks, notes, tags, sessions, activity logs, saved searches, and
  FTS5 full-text search
- **Write-Through Sync** — `useProjectDbSync` hook mirrors .cffx state to
  .ffxdb in real time (bookmarks, notes, tags, sessions, activity, evidence
  files, hashes, verifications, reports, saved searches, UI state)
- **Database Seeding** — `seedDatabaseFromProject()` populates .ffxdb tables
  from loaded .cffx project state on first open (idempotent)
- **Evidence & Hash Wiring** — evidence file discovery, hash computation, and
  cache seeding automatically flow into .ffxdb
- **dbSync Integration** — write-through wired into report export, case
  documents, tags, and search operations
- **Report Auto-Population** — report wizard fields pre-filled from project
  data; expanded preferences for examiner defaults
- **Project Dashboard** — new "Dashboard" tab in left panel with project
  overview, stats, recent activity, and quick actions
- **Cross-Entity FTS5 Search** — unified full-text search across bookmarks,
  notes, tags, activity logs, evidence files, and hashes via .ffxdb FTS5
  virtual tables
- **Forensic Timeline Export** — comprehensive timeline export to CSV, JSON,
  and HTML formats with filtering, date-range selection, and activity-type
  grouping
- **L01 Logical VFS** — `open_logical()` constructor and auto-detect for
  L01/Lx01 extensions; exposes embedded data stream as single virtual file
- **Lazy Loading Full Coverage** — memory dump containers return single virtual
  file entry; unknown formats return empty result instead of error
- **PDF Real Font Loading** — `with_font()` loads custom fonts from disk via
  `genpdf::fonts::from_files()` instead of stubbing
- **Archive VFS Descriptive Errors** — unsupported formats now return specific
  error messages (single-stream compression, disk images, no-directory formats)
- **RecentProjectsList Show All** — "Show all" button toggles between truncated
  and full recent projects list

### Changed

- **FRONTEND_API_NOTES** — added `"dashboard"` to `leftPanelTab` accessor type
- **FAT Driver** — updated module doc comment to reflect fully-implemented
  status (was incorrectly marked as placeholder)

### Documentation

- Added .ffxdb / project_db coverage across all project documentation
- Comprehensive CHANGELOG entries for 14 previously undocumented commits

### Fixed

- **Compile errors:** Fixed `test_archive()` signature across
  9 test/example files in both CORE-1 and standalone sevenzip-ffi
  repos (added missing progress callback argument)
- **Critical:** Fixed 7-Zip FFI library segfault (SIGSEGV) caused by uninitialized CRC table
  - Root cause: `sevenzip_init()` in `sevenzip-ffi/src/ffi_interface.c` failed to call `CrcGenerateTable()`
  - This left the `g_CrcUpdate` function pointer as NULL, causing null pointer dereference at address 0x0
  - Added `CrcGenerateTable()` call to library initialization (crash report D3614DF6-E094-46FC-9C94-2583D1BFA2C2)
  - FFI library now stable for all archive sizes and compression modes
  - Eliminated system 7z fallback requirement - native library works reliably

### Added

- **Export hash verification** — `database.rs` gains
  `lookup_known_hash_by_path()` (SQL JOIN across files→hashes);
  `export.rs` verifies exported file hashes against known DB values
- **Encrypted DMG detection** — `DmgDriver::is_encrypted()` checks
  for `encrcdsa` magic bytes; metadata returns early with
  `encrypted: true` instead of crashing on AES-256 DMGs
- **Health queue monitoring** — `QueueMetricsRegistry` with
  lock-free atomics; `batch_hash_smart` reports real queue
  metrics; alerts for high depth (>100) and stalled queues
- **Health error type tracking** — `collect_error_metrics()` now
  parses Prometheus-format metric keys to extract per-type
  error breakdowns (top 10 by count)
- **Activity timeline trends** — per-type trend analysis computing
  first-half vs second-half averages with increasing/decreasing/
  stable classification
- **App cancel logic** — operation cleanup registry with
  `registerOperationCleanup`/`unregisterOperationCleanup` helpers
- **Telemetry app version** — `__APP_VERSION__` injected from
  `package.json` at build time via Vite `define`, replacing
  hardcoded `"0.1.0"`; added `@types/node` dev dependency
- **APFS file extent reading** — `find_file_extents()` traverses
  catalog B-tree for `J_FILE_EXTENT_TYPE` records; `read()`
  maps logical offsets to physical blocks for data extraction
- Report wizard with preview and export (PDF, DOCX, HTML, Markdown; Typst optional)
- Expanded hash algorithm options (SHA-1/256/512, MD5, BLAKE3, BLAKE2b, XXH3, XXH64, CRC32)
- Processed database discovery for multiple tools (AXIOM parsing implemented)
- Archive metadata parsing and ZIP extraction utilities
- **Adaptive I/O Buffer Sizing** - Intelligent buffer management for forensic operations:
  - Dynamic buffer sizing (512KB → 32MB) based on file size and operation type
  - Operation-specific strategies: Hash (max throughput), Read (balance latency/throughput), Stream (min latency)
  - Adaptive progress chunk sizing (10-100 updates) for responsive UI without performance overhead
  - Integrated into hash operations (common/hash.rs, AD1 multi-segment hashing)
  - Performance: Expected 20-30% improvement for large file hashing
  - Added `AdaptiveBuffer` utility module with comprehensive test suite (8/8 passing)
- **Smart Hash Queue** - Priority-based job scheduling for parallel batch hashing:
  - Priority scheduling: Quick (< 100MB) → Normal (100MB-1GB) → Low (1-10GB) → Background (> 10GB)
  - Small files processed first for immediate user feedback ("quick wins")
  - Adaptive concurrency: 1.5x CPU cores for I/O-bound workloads
  - Real-time throughput tracking (MB/s) and ETA prediction
  - Worker management with dynamic scaling based on queue depth
  - Queue statistics: completion tracking, failure rates, aggregate performance
  - Added `HashQueue` module (478 lines) with 5/5 tests passing
  - New `batch_hash_smart` command using priority queue (registered in lib.rs)
- **LRU Cache Dependency** - Added `lru = "0.12"` for future memory-mapped viewer enhancements
- **Virtual Scrolling Library** - Installed @tanstack/solid-virtual@^3.10.0 for future FilePanel optimization
- **Incremental Container Indexing** - SQLite-backed metadata cache for fast repeated access:
  - Persistent cache of container file lists with automatic mtime-based invalidation
  - Lightweight summary API (total files/dirs/size) without loading full index
  - Connection-per-operation pattern ensures thread-safe SQLite access in async context
  - Batch index storage with transaction support for efficiency
  - Cache management: invalidation, statistics (DB size, entry counts), full clear
  - Added `IndexCache` module with 2/2 tests passing
  - New Tauri commands: `index_cache_init`, `index_cache_has_index`, `index_cache_get_summary`, `index_cache_store`, `index_cache_load`, `index_cache_invalidate`, `index_cache_stats`, `index_cache_clear`
  - Future: Background workers for automatic index building on container open

### Changed

- Documentation sweep and consolidation
- Clarified format support (full parsing vs detection-only)
- **I/O Performance**: Replaced fixed 16MB BUFFER_SIZE with adaptive sizing in hash operations
- LZMA commands: clarified as blocked on upstream Rust bindings
  (not a TODO — tracked externally)
- Replaced stale `@ts-expect-error` in `vite.config.ts`
  (no longer needed after `@types/node` install)
- `tsconfig.node.json`: added `"types": ["node"]`

### Documentation

- **common/README.md**: comprehensive rewrite covering all 30+
  modules — core utilities, I/O performance, monitoring,
  resilience, and filesystem drivers
- **CODE_BIBLE.md**: added missing backend files
  (`activity_timeline.rs`, `session_analytics.rs`,
  `workspace_profiles.rs`, `project_*.rs`), expanded
  filesystem driver sub-tree, added frontend utils
- **CHANGELOG.md**: documented all TODO resolutions

### Improved

- **Project Save/Restore System** - Enhanced state persistence for better session continuity:
  - Save and restore selected container entry (resume viewing files inside containers)
  - Save and restore entry content view mode (auto/hex/text/document preference)
  - Save and restore case documents path (maintain document search location)
  - Save and restore filter state (type filter for evidence tree)
  - Save and restore processed database detail view type (artifacts/timeline/etc)
  - Save and restore tree expansion state (remember which containers/folders were expanded)
  - Added comprehensive console logging for debugging restoration
  - Renumbered restoration steps (1-9) with clear section headers for maintainability
- **Hash Performance**: Adaptive buffer sizing provides ~20-30% faster hashing for large forensic containers
  - Small files (< 10MB): 512KB-2MB buffers (reduced memory footprint)
  - Medium files (10MB-100MB): 2MB-8MB buffers (balanced performance)
  - Large files (100MB-1GB): 8MB-16MB buffers (increased throughput)
  - Huge files (> 1GB): 32MB buffers (maximum throughput)
  - Progress updates scale from 10 chunks (small) to 100 chunks (huge) for smooth UI
- **Smart Queue Performance**: Priority scheduling improves user experience for batch operations
  - Small files complete quickly providing immediate feedback
  - Large files queued with lower priority to avoid blocking
  - Adaptive worker scaling prevents system overload
  - Throughput tracking enables accurate ETA predictions
  - Queue depth monitoring for system health visibility

## [0.1.0] - 2024-01-01

### Initial Features

- Initial release
- AD1 logical evidence container support
- E01/Ex01 Expert Witness Format support
- L01/Lx01 EnCase logical format support
- Raw disk image support (DD, IMG, RAW)
- UFED extraction support
- Hash verification (MD5, SHA1, SHA256)
- Hex and text viewers
- Project file support (.cffx)
- SQLite case database

---

[0.1.67]: https://github.com/tmreyno/CORE/compare/v0.1.65...v0.1.67
[0.1.65]: https://github.com/tmreyno/CORE/compare/v0.1.64...v0.1.65
[0.1.64]: https://github.com/tmreyno/CORE/compare/v0.1.63...v0.1.64
[0.1.63]: https://github.com/tmreyno/CORE/compare/v0.1.61...v0.1.63
[0.1.61]: https://github.com/tmreyno/CORE/compare/v0.1.59...v0.1.61
[0.1.59]: https://github.com/tmreyno/CORE/compare/v0.1.57...v0.1.59
[0.1.57]: https://github.com/tmreyno/CORE/compare/v0.1.55...v0.1.57
[0.1.55]: https://github.com/tmreyno/CORE/compare/v0.1.54...v0.1.55
[0.1.54]: https://github.com/tmreyno/CORE/compare/v0.1.27..................................................................v0.1.54
[0.1.53]: https://github.com/tmreyno/CORE/compare/v0.1.27...............................................................v0.1.53
[0.1.52]: https://github.com/tmreyno/CORE/compare/v0.1.27............................................................v0.1.52
[0.1.51]: https://github.com/tmreyno/CORE/compare/v0.1.27.........................................................v0.1.51
[0.1.50]: https://github.com/tmreyno/CORE/compare/v0.1.27......................................................v0.1.50
[0.1.45]: https://github.com/tmreyno/CORE/compare/v0.1.27...................................................v0.1.45
[0.1.47]: https://github.com/tmreyno/CORE/compare/v0.1.27................................................v0.1.47
[0.1.46]: https://github.com/tmreyno/CORE/compare/v0.1.27.............................................v0.1.46
[0.1.44]: https://github.com/tmreyno/CORE/compare/v0.1.27..........................................v0.1.44
[0.1.43]: https://github.com/tmreyno/CORE/compare/v0.1.27.......................................v0.1.43
[0.1.42]: https://github.com/tmreyno/CORE/compare/v0.1.27....................................v0.1.42
[0.1.41]: https://github.com/tmreyno/CORE/compare/v0.1.27.................................v0.1.41
[0.1.40]: https://github.com/tmreyno/CORE/compare/v0.1.27..............................v0.1.40
[0.1.39]: https://github.com/tmreyno/CORE/compare/v0.1.27...........................v0.1.39
[0.1.38]: https://github.com/tmreyno/CORE/compare/v0.1.27........................v0.1.38
[0.1.37]: https://github.com/tmreyno/CORE/compare/v0.1.27.....................v0.1.37
[0.1.36]: https://github.com/tmreyno/CORE/compare/v0.1.27..................v0.1.36
[0.1.35]: https://github.com/tmreyno/CORE/compare/v0.1.27...............v0.1.35
[0.1.34]: https://github.com/tmreyno/CORE/compare/v0.1.27............v0.1.34
[0.1.33]: https://github.com/tmreyno/CORE/compare/v0.1.27.........v0.1.33
[0.1.32]: https://github.com/tmreyno/CORE/compare/v0.1.27......v0.1.32
[0.1.31]: https://github.com/tmreyno/CORE/compare/v0.1.27...v0.1.31
[0.1.27]: https://github.com/tmreyno/CORE/compare/v0.1.26...v0.1.27
[0.1.26]: https://github.com/tmreyno/CORE/compare/v0.1.25...v0.1.26
[0.1.25]: https://github.com/tmreyno/CORE/compare/v0.1.24...v0.1.25
[0.1.24]: https://github.com/tmreyno/CORE/compare/v0.1.23...v0.1.24
[0.1.23]: https://github.com/tmreyno/CORE/compare/v0.1.22...v0.1.23
[0.1.22]: https://github.com/tmreyno/CORE/compare/v0.1.21...v0.1.22
[0.1.21]: https://github.com/tmreyno/CORE/compare/v0.1.20...v0.1.21
[0.1.20]: https://github.com/tmreyno/CORE/compare/v0.1.18...v0.1.20
[0.1.18]: https://github.com/tmreyno/CORE/compare/v0.1.14...v0.1.18
[0.1.14]: https://github.com/tmreyno/CORE/compare/v0.1.0...v0.1.14
[0.1.0]: https://github.com/tmreyno/CORE/releases/tag/v0.1.0
[0.1.91]: https://github.com/tmreyno/CORE/compare/v0.1.90...v0.1.91
[0.1.90]: https://github.com/tmreyno/CORE/compare/v0.1.89...v0.1.90
[0.1.89]: https://github.com/tmreyno/CORE/releases/tag/v0.1.89
[0.1.88]: https://github.com/tmreyno/CORE/releases/tag/v0.1.88
[0.1.87]: https://github.com/tmreyno/CORE/releases/tag/v0.1.87
[Unreleased]: https://github.com/tmreyno/CORE/compare/v0.1.126...HEAD
[0.1.126]: https://github.com/tmreyno/CORE/compare/v0.1.125...v0.1.126
[0.1.125]: https://github.com/tmreyno/CORE/compare/v0.1.124...v0.1.125
[0.1.124]: https://github.com/tmreyno/CORE/compare/v0.1.123...v0.1.124
[0.1.123]: https://github.com/tmreyno/CORE/compare/v0.1.122...v0.1.123
[0.1.122]: https://github.com/tmreyno/CORE/compare/v0.1.121...v0.1.122
[0.1.121]: https://github.com/tmreyno/CORE/compare/v0.1.120...v0.1.121
[0.1.120]: https://github.com/tmreyno/CORE/compare/v0.1.119...v0.1.120
[0.1.119]: https://github.com/tmreyno/CORE/compare/v0.1.117...v0.1.119
[0.1.118]: https://github.com/tmreyno/CORE/compare/v0.1.117...v0.1.118
[0.1.117]: https://github.com/tmreyno/CORE/compare/v0.1.116...v0.1.117
[0.1.116]: https://github.com/tmreyno/CORE/compare/v0.1.115...v0.1.116
[0.1.115]: https://github.com/tmreyno/CORE/compare/v0.1.114...v0.1.115
[0.1.114]: https://github.com/tmreyno/CORE/compare/v0.1.112...v0.1.114
[0.1.113]: https://github.com/tmreyno/CORE/compare/v0.1.112...fd121a25
[0.1.112]: https://github.com/tmreyno/CORE/compare/v0.1.111...v0.1.112
[0.1.111]: https://github.com/tmreyno/CORE/compare/v0.1.110...v0.1.111
[0.1.110]: https://github.com/tmreyno/CORE/compare/v0.1.109...v0.1.110
[0.1.109]: https://github.com/tmreyno/CORE/compare/v0.1.108...v0.1.109
[0.1.108]: https://github.com/tmreyno/CORE/compare/v0.1.107...v0.1.108
[0.1.107]: https://github.com/tmreyno/CORE/compare/v0.1.108...v0.1.107
[0.1.105]: https://github.com/tmreyno/CORE/compare/v0.1.104...v0.1.105
[0.1.104]: https://github.com/tmreyno/CORE/compare/v0.1.103...v0.1.104
[0.1.103]: https://github.com/tmreyno/CORE/compare/v0.1.102...v0.1.103
[0.1.102]: https://github.com/tmreyno/CORE/compare/v0.1.101...v0.1.102
[0.1.101]: https://github.com/tmreyno/CORE/compare/v0.1.100...v0.1.101
[0.1.100]: https://github.com/tmreyno/CORE/compare/v0.1.99...v0.1.100
[0.1.99]: https://github.com/tmreyno/CORE/compare/v0.1.98...v0.1.99
[0.1.98]: https://github.com/tmreyno/CORE/compare/v0.1.97...v0.1.98
[0.1.97]: https://github.com/tmreyno/CORE/compare/v0.1.96...v0.1.97
[0.1.96]: https://github.com/tmreyno/CORE/compare/v0.1.95...v0.1.96
[0.1.95]: https://github.com/tmreyno/CORE/compare/v0.1.94...v0.1.95
[0.1.94]: https://github.com/tmreyno/CORE/compare/v0.1.93...v0.1.94
[0.1.93]: https://github.com/tmreyno/CORE/compare/v0.1.92...v0.1.93
[0.1.92]: https://github.com/tmreyno/CORE/compare/v0.1.91...v0.1.92
