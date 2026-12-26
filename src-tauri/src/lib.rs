// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

#![recursion_limit = "1024"]

//! FFX - Forensic File Xplorer Library
//!
//! This library provides parsing, verification, and extraction capabilities
//! for forensic disk image and logical evidence container formats.
//!
//! ## Supported Formats
//!
//! | Format | Module    | Description                                    |
//! |--------|-----------|------------------------------------------------|
//! | AD1    | `ad1`     | AccessData Logical Image (FTK)                 |
//! | E01    | `ewf`     | Expert Witness Format / EnCase (physical)      |
//! | L01    | `ewf`     | EnCase Logical Evidence File                   |
//! | Ex01   | `ewf`     | Expert Witness Format v2 (physical)            |
//! | Lx01   | `ewf`     | EnCase Logical Evidence v2                     |
//! | RAW    | `raw`     | dd-style images (.dd, .raw, .img, .001)        |
//! | 7z     | `archive` | 7-Zip archives (metadata only)                 |
//! | ZIP    | `archive` | ZIP/ZIP64 archives (metadata only)             |
//! | RAR    | `archive` | RAR4/RAR5 archives (metadata only)             |
//!
//! ## Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │  Tauri Commands (commands/)                                 │
//! │   - container: AD1 operations (V1 and V2)                   │
//! │   - lazy_loading: Unified lazy loading                      │
//! │   - archive: ZIP, 7z, RAR, TAR operations                   │
//! │   - ewf: E01/L01 operations                                 │
//! │   - raw: Raw disk image operations                          │
//! │   - vfs: Virtual filesystem mounting                        │
//! │   - hash: Batch hashing operations                          │
//! │   - system: System stats monitoring                         │
//! │   - analysis: Hex dump, entropy analysis                    │
//! │   - database: SQLite persistence                            │
//! │   - project: Project file handling                          │
//! │   - viewer: File viewer operations                          │
//! │   - discovery: Evidence file discovery                      │
//! ├─────────────────────────────────────────────────────────────┤
//! │  Container Abstraction (containers.rs)                      │
//! │   - ContainerInfo, ContainerKind                            │
//! │   - Auto-detection by signature and extension               │
//! │   - Unified info/verify/extract interface                   │
//! ├─────────────────────────────────────────────────────────────┤
//! │  Format Parsers                                             │
//! │   ┌─────────┬─────────┬─────────┬─────────┬─────────┐      │
//! │   │  ad1.rs │  ewf.rs │  l01.rs │  raw.rs │archive.rs│     │
//! │   │  ufed.rs│         │         │         │         │      │
//! │   └─────────┴─────────┴─────────┴─────────┴─────────┘      │
//! ├─────────────────────────────────────────────────────────────┤
//! │  Common Utilities (common/)                                 │
//! │   - hash.rs:     Streaming hashers (SHA, BLAKE3, XXH3)     │
//! │   - binary.rs:   Little-endian binary reading              │
//! │   - segments.rs: Multi-segment file discovery              │
//! │   - io_pool.rs:  File handle pooling                       │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! ## Tauri Integration
//!
//! All parsing operations run on blocking threads to prevent UI freezing.
//! Progress events are emitted via Tauri's event system:
//!
//! - `scan-file-found`: File discovered during directory scan
//! - `verify-progress`: Hash verification progress (current, total, percent)
//! - `segment-verify-progress`: Per-segment verification progress
//!
//! ## Performance Considerations
//!
//! - **Streaming I/O**: Large files use buffered/memory-mapped I/O
//! - **Parallel hashing**: BLAKE3 uses rayon for parallel processing
//! - **Pipelined I/O**: Separate reader/hasher threads for throughput
//! - **LRU caching**: AD1 decompressed blocks cached for random access
//!
//! ## Forensic Standards Compliance
//!
//! This library prioritizes forensic correctness:
//! - Read-only operations (never modifies source files)
//! - Hash verification against stored checksums
//! - Companion log parsing for chain-of-custody metadata
//! - Byte-accurate extraction preserving timestamps

// =============================================================================
// Module Declarations
// =============================================================================

// --- Always available (shared by all flavors) ---
pub mod ad1; // AccessData Logical Image (FTK)
pub mod app_paths; // App-owned runtime storage and temp path constants
pub mod archive; // Archive formats (7z, ZIP, RAR, etc.) - READ ONLY
#[cfg(test)]
mod test_fixtures;

pub mod commands; // Tauri command handlers (organized by feature)
pub mod common; // Shared utilities (hash, binary, segments)
pub mod containers; // Container abstraction layer
pub mod database; // SQLite persistence layer
pub mod ewf; // Expert Witness Format (E01/L01/Ex01/Lx01) parser
pub mod formats; // Centralized format definitions and detection
pub mod l01_writer; // Pure-Rust L01 logical evidence file writer
pub mod logging; // Logging and tracing configuration
pub mod menu; // Native menu bar and multi-window support
pub mod project; // Project file handling (.cffx)
pub mod project_db; // Per-project SQLite database (.ffxdb)
pub mod raw; // Raw disk images (.dd, .raw, .img, .001, etc.)
pub mod ufed; // UFED containers (UFD, UFDR, UFDX)

// Project merging in the shared persistence layer uses absolute timestamp ordering.
pub mod activity_timeline;

// --- Review/Full only (viewers, reports, search, analysis, processed DBs) ---
#[cfg(feature = "flavor-review")]
pub mod dedup; // File deduplication engine
#[cfg(feature = "flavor-review")]
pub mod processed; // Processed forensic databases (AXIOM, PA, etc.)
#[cfg(feature = "flavor-review")]
pub mod project_comparison; // Project comparison and merge
#[cfg(feature = "flavor-review")]
pub mod project_recovery; // Project backup, recovery, and version history
#[cfg(feature = "flavor-review")]
pub mod project_templates; // Project templates for rapid initialization
#[cfg(feature = "flavor-review")]
pub mod report; // Forensic report generation (PDF, DOCX, HTML)
#[cfg(feature = "flavor-review")]
pub mod search; // Full-text search engine (Tantivy)
#[cfg(feature = "flavor-review")]
mod text_encoding;
pub mod viewer; // File viewers (hex, text, document) — document/ submodule gated by flavor-review
#[cfg(feature = "flavor-review")]
mod workspace_profile_defaults; // Default profile builders (Investigation, Analysis, etc.)
#[cfg(feature = "flavor-review")]
mod workspace_profile_types; // Type definitions for workspace profiles
#[cfg(feature = "flavor-review")]
pub mod workspace_profiles; // Workspace profiles for different scenarios

use tracing::info;

// =============================================================================
// Application Entry Point
// =============================================================================

/// Common setup logic shared by all build flavors.
///
/// Returns immediately — all initialization is deferred to a background thread
/// so the window appears as fast as possible. By the time the frontend JS bundle
/// loads and the user can interact, the deferred init will have completed.
fn common_setup(
    app: &mut tauri::App,
    run_start: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "setup() callback"
    );

    let app_handle = app.handle().clone();
    std::thread::spawn(move || {
        deferred_init(app_handle, run_start);
    });

    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "setup() complete — deferred init spawned"
    );
    Ok(())
}

/// Run all initialization work in background after the window is visible.
fn deferred_init(app_handle: tauri::AppHandle, run_start: std::time::Instant) {
    // Pre-warm rayon thread pool (first use is slow)
    let rayon_start = std::time::Instant::now();
    let _: Vec<_> = (0..rayon::current_num_threads()).collect();
    rayon::scope(|_| {});
    info!(
        elapsed_ms = rayon_start.elapsed().as_millis(),
        threads = rayon::current_num_threads(),
        "Rayon thread pool warmed"
    );

    // Initialize system stats in background (expensive sysinfo refresh — spawns its own thread)
    commands::system::init_system_stats_background();

    // Detect portable mode (must complete before database init — determines DB path)
    commands::portable::init_portable_mode();

    // Clean stale preview/temp artifacts once per backend process start.
    // This avoids frontend reload/HMR teardown repeatedly invoking cache cleanup.
    let _ = commands::system::cleanup_preview_cache_blocking();

    // Register archive operations bridge for UFED ZIP container support
    ufed::init_archive_bridge();

    // Register UFED detection bridge for archive::info() UFED-in-ZIP detection
    archive::init_archive_ufed_bridge();

    // Initialize database (after portable mode is resolved)
    let db_start = std::time::Instant::now();
    let _ = database::get_db();
    info!(
        elapsed_ms = db_start.elapsed().as_millis(),
        "Database initialized"
    );

    // Start background system stats monitoring
    commands::system::start_system_stats_monitor(app_handle);

    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "Deferred init complete"
    );
}

/// Common window event handler shared by all build flavors.
fn common_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if let tauri::WindowEvent::Focused(true) = event {
        let _ = menu::refresh_project_menu(window);
    }
    if let tauri::WindowEvent::Destroyed = event {
        menu::forget_window(window.label());
        #[cfg(feature = "flavor-review")]
        search::remove_search_index(window.label());
        // Project cleanup cancels both pending and active hash work for this window.
        commands::project_db::cleanup_window_project_db(window.label());
    }
}

/// Common run event handler shared by all build flavors (macOS keep-alive).
fn common_run_event(_app_handle: &tauri::AppHandle, event: tauri::RunEvent) {
    match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            api.prevent_exit();
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } if !has_visible_windows => {
            if let Err(e) = menu::create_new_window_from_app(_app_handle) {
                eprintln!("Failed to create window on reopen: {e}");
            }
        }
        _ => {}
    }
}

/// Main entry point — dispatches to the correct build flavor at compile time.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();

    #[cfg(feature = "flavor-review")]
    run_full(context);

    #[cfg(not(feature = "flavor-review"))]
    run_acquire(context);
}

// =============================================================================
// Full Build (all commands)
// =============================================================================

#[cfg(feature = "flavor-review")]
fn run_full(context: tauri::Context) {
    let run_start = std::time::Instant::now();
    info!("Tauri run() started (full build)");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(report::commands::ReportState::default())
        .menu(menu::build_menu)
        .on_menu_event(menu::handle_menu_event)
        .setup(move |app| common_setup(app, run_start))
        .invoke_handler(tauri::generate_handler![
            // =====================================================================
            // SHARED commands (present in all build flavors)
            // =====================================================================
            // Container commands (V1)
            commands::logical_info,
            commands::logical_info_fast,
            commands::get_stored_hashes_only,
            commands::container_read_entry_chunk,
            commands::container_extract_entry_to_temp,
            commands::ad1_hash_segments,
            // Container commands (V2 - based on libad1, ~8000x faster)
            commands::container_get_root_children_v2,
            commands::container_get_children_at_addr_v2,
            commands::container_get_item_metadata_v2,
            commands::container_get_items_metadata_v2,
            commands::container_get_status_v2,
            commands::container_get_info_v2,
            // Lazy loading commands
            commands::lazy_get_container_summary,
            commands::lazy_get_root_children,
            commands::lazy_get_children,
            commands::lazy_get_settings,
            commands::lazy_update_settings,
            // Archive commands (inspection only - no creation)
            commands::archive::metadata::archive_get_tree,
            commands::archive::metadata::archive_get_metadata,
            commands::archive::extraction::archive_extract_entry,
            commands::archive::extraction::archive_read_entry_chunk,
            commands::archive::nested::nested_archive_read_entry_chunk,
            commands::archive::nested::nested_container_get_tree,
            commands::archive::nested::nested_container_get_info,
            commands::archive::nested::nested_container_clear_cache,
            // UFED commands
            commands::ufed::ufed_info,
            commands::ufed::ufed_info_fast,
            commands::ufed::ufed_verify,
            commands::ufed::ufed_get_stats,
            commands::ufed::ufed_extract,
            // EWF/E01 verify
            commands::e01_v3_verify,
            commands::ad1_verify_embedded,
            commands::evidence_segment_inventory,
            // RAW verify
            commands::raw_verify,
            // VFS commands
            commands::vfs_mount_image,
            commands::vfs_list_dir,
            commands::vfs_read_file,
            commands::vfs_export_file,
            commands::vfs_export_ntfs_tree,
            commands::vfs_export_verified,
            commands::vfs_export_status,
            commands::vfs_close_container,
            commands::vfs_clear_pool,
            // Hash commands
            commands::batch_hash,
            commands::hash_queue_pause,
            commands::hash_queue_stop,
            commands::hash_queue_resume,
            commands::hash_queue_clear_completed,
            commands::hash_container_segments,
            // System commands
            commands::get_system_stats,
            commands::cleanup_preview_cache,
            commands::write_text_file,
            commands::read_text_file,
            commands::get_audit_log_path,
            commands::read_audit_log,
            commands::get_project_audit_log_path,
            commands::read_project_audit_log,
            commands::list_drives,
            commands::check_path_writable,
            commands::remount_read_only,
            commands::restore_mount,
            commands::get_current_username,
            commands::get_hostname,
            commands::get_app_version,
            commands::get_system_health_report,
            commands::collect_support_logs,
            commands::check_full_disk_access,
            commands::open_full_disk_access_settings,
            // Portable mode commands
            commands::portable::portable_get_status,
            commands::portable::portable_ensure_dirs,
            // Device / privilege commands
            commands::device::check_privilege,
            commands::device::get_device_size,
            commands::device::list_physical_disks,
            commands::device::request_elevation,
            commands::device::read_raw_device,
            // Memory capture commands
            commands::memory_capture::memory_capture_info,
            commands::memory_capture::memory_capture,
            commands::memory_capture::memory_capture_cancel,
            // Triage collection commands
            commands::triage::triage_get_profiles,
            commands::triage::triage_collect,
            commands::triage::triage_cancel,
            // Companion file commands
            commands::companion::write_companion_file,
            commands::companion::read_companion_file,
            commands::companion::find_companion_file,
            commands::companion::scan_for_acquisitions,
            // Analysis commands
            commands::read_file_bytes,
            // Discovery commands
            commands::path_exists,
            commands::path_is_directory,
            commands::list_directory,
            commands::discover_evidence_files,
            commands::scan_for_processed_databases,
            commands::scan_directory,
            commands::scan_directory_recursive,
            commands::scan_directory_streaming,
            commands::find_case_documents,
            commands::find_coc_forms,
            commands::find_case_document_folders,
            commands::discover_case_documents,
            commands::create_folders_from_template,
            commands::create_directory,
            // Database commands (app-level)
            commands::db_get_or_create_session,
            commands::db_get_recent_sessions,
            commands::db_get_last_session,
            commands::db_upsert_file,
            commands::db_get_files_for_session,
            commands::db_get_file_by_path,
            commands::db_insert_hash,
            commands::db_get_hashes_for_file,
            commands::db_get_latest_hash,
            commands::db_insert_verification,
            commands::db_get_verifications_for_file,
            commands::db_save_open_tabs,
            commands::db_get_open_tabs,
            commands::db_set_setting,
            commands::db_get_setting,
            // Project database commands (.ffxdb) — core
            commands::project_db_open,
            commands::project_db_close,
            commands::project_db_is_open,
            commands::project_db_path,
            commands::project_db_get_stats,
            commands::project_db_insert_activity,
            commands::project_db_query_activities,
            commands::project_db_count_activities,
            commands::project_db_upsert_session,
            commands::project_db_get_sessions,
            commands::project_db_end_session,
            commands::project_db_upsert_user,
            commands::project_db_get_users,
            commands::project_db_upsert_evidence_file,
            commands::project_db_batch_upsert_evidence_files,
            commands::project_db_get_evidence_files,
            commands::project_db_get_evidence_file_by_path,
            commands::project_db_insert_hash,
            commands::project_db_hash_source_and_insert,
            commands::project_db_get_hashes_for_file,
            commands::project_db_get_hashes_for_source,
            commands::project_db_summarize_hashes_by_algorithm,
            commands::project_db_get_latest_hash,
            commands::project_db_get_latest_hash_for_source,
            commands::project_db_lookup_hash_by_path,
            commands::project_db_insert_verification,
            commands::project_db_get_verifications_for_hash,
            commands::project_db_summarize_verifications_by_result,
            commands::project_db_upsert_artifact,
            commands::project_db_get_artifact,
            commands::project_db_list_artifacts,
            commands::project_db_list_artifacts_for_evidence,
            commands::project_db_list_artifacts_by_category,
            commands::project_db_summarize_artifacts_by_category,
            commands::project_db_summarize_artifacts_by_evidence,
            commands::project_db_summarize_artifacts_by_extractor,
            commands::project_db_extract_artifact_source,
            commands::project_db_collect_system_identity_sources,
            commands::project_db_collect_binary_artifact_sources,
            commands::project_db_get_source_analysis,
            commands::project_db_list_source_analyses,
            commands::project_db_summarize_source_analyses_by_category,
            commands::project_db_analyze_source_and_insert,
            commands::project_db_upsert_bookmark,
            commands::project_db_get_bookmarks,
            commands::project_db_recover_annotations,
            commands::project_db_delete_bookmark,
            commands::project_db_upsert_note,
            commands::project_db_get_notes,
            commands::project_db_delete_note,
            commands::project_db_upsert_tag,
            commands::project_db_get_tags,
            commands::project_db_delete_tag,
            commands::project_db_assign_tag,
            commands::project_db_remove_tag,
            commands::project_db_get_tags_for_target,
            commands::project_db_insert_report,
            commands::project_db_get_reports,
            commands::open_report_document,
            commands::project_db_upsert_saved_search,
            commands::project_db_get_saved_searches,
            commands::project_db_insert_recent_search,
            commands::project_db_upsert_case_document,
            commands::project_db_get_case_documents,
            commands::project_db_set_ui_state,
            commands::project_db_get_ui_state,
            // Project database — processed databases
            commands::project_db_upsert_processed_database,
            commands::project_db_get_processed_databases,
            commands::project_db_get_processed_database_by_path,
            commands::project_db_delete_processed_database,
            commands::project_db_upsert_processed_db_integrity,
            commands::project_db_get_processed_db_integrity,
            commands::project_db_upsert_processed_db_metrics,
            commands::project_db_get_processed_db_metrics,
            commands::project_db_upsert_axiom_case_info,
            commands::project_db_get_axiom_case_info,
            commands::project_db_get_all_axiom_case_info,
            commands::project_db_insert_axiom_evidence_source,
            commands::project_db_get_axiom_evidence_sources,
            commands::project_db_insert_axiom_search_result,
            commands::project_db_get_axiom_search_results,
            commands::project_db_upsert_artifact_categories,
            commands::project_db_get_artifact_categories,
            // Project database — export history
            commands::project_db_insert_export,
            commands::project_db_update_export,
            commands::project_db_get_exports,
            commands::project_db_delete_export,
            // Project database — COC items
            commands::project_db_insert_coc_item,
            commands::project_db_upsert_coc_item,
            commands::project_db_sync_coc_items,
            commands::project_db_get_coc_items,
            commands::project_db_delete_coc_item,
            // Project database — COC immutability
            commands::project_db_lock_coc_item,
            commands::project_db_amend_coc_item,
            commands::project_db_get_coc_amendments,
            commands::project_db_get_coc_audit_log,
            commands::project_db_insert_coc_audit_entry,
            // Project database — COC transfers
            commands::project_db_upsert_coc_transfer,
            commands::project_db_get_coc_transfers,
            commands::project_db_get_all_coc_transfers,
            commands::project_db_delete_coc_transfer,
            // Project database — evidence collections
            commands::project_db_upsert_evidence_collection,
            commands::project_db_get_evidence_collections,
            commands::project_db_delete_evidence_collection,
            commands::project_db_get_evidence_collection_by_id,
            commands::project_db_export_evidence_collection_package,
            commands::project_db_import_evidence_collection_package,
            commands::project_db_update_evidence_collection_status,
            // Project database — collected items
            commands::project_db_upsert_collected_item,
            commands::project_db_get_collected_items,
            commands::project_db_get_all_collected_items,
            commands::project_db_delete_collected_item,
            // Project database — evidence data alternatives
            commands::project_db_upsert_evidence_data_alternative,
            commands::project_db_get_evidence_data_alternatives,
            commands::project_db_get_evidence_data_alternatives_by_file,
            commands::project_db_delete_evidence_data_alternative,
            commands::project_db_delete_evidence_data_alternatives_for_item,
            // Project database — annotations
            commands::project_db_insert_annotation,
            commands::project_db_update_annotation,
            commands::project_db_get_annotations_for_path,
            commands::project_db_get_all_annotations,
            commands::project_db_delete_annotation,
            // Project database — FTS + utilities
            commands::project_db_rebuild_fts,
            commands::project_db_fts_search,
            commands::project_db_integrity_check,
            commands::project_db_wal_checkpoint,
            commands::project_db_backup,
            commands::project_db_vacuum,
            commands::project_db_upsert_form_submission,
            commands::project_db_get_form_submission,
            commands::project_db_list_form_submissions,
            commands::project_db_delete_form_submission,
            // Project commands
            commands::project_get_default_path,
            commands::project_check_exists,
            commands::project_save,
            commands::project_load,
            // Export command (unified copy/export)
            commands::export_files,
            commands::cancel_export,
            // Window management
            menu::new_window,
            menu::get_window_labels,
            menu::set_project_menu_state,
            commands::mark_startup_ready,
            // =====================================================================
            // ACQUIRE commands (acquisition, imaging, drive ops)
            // =====================================================================
            // Archive creation commands (sevenzip-ffi)
            commands::create_7z_archive,
            commands::archive::tools::test_7z_archive,
            commands::estimate_archive_size,
            commands::cancel_archive_creation,
            commands::archive::tools::repair_7z_archive,
            commands::archive::tools::validate_7z_archive,
            commands::archive::tools::get_last_archive_error,
            commands::archive::tools::clear_last_archive_error,
            commands::archive::tools::encrypt_data_native,
            commands::archive::tools::decrypt_data_native,
            commands::archive::tools::extract_split_7z_archive,
            commands::archive::tools::compress_to_lzma,
            commands::archive::tools::decompress_lzma,
            commands::archive::tools::compress_to_lzma2,
            commands::archive::tools::decompress_lzma2,
            // EWF/E01 export commands (libewf-ffi)
            commands::ewf_get_version,
            commands::ewf_create_image,
            commands::ewf_cancel_export,
            commands::ewf_read_image_info,
            // Raw disk image export commands (.dd/.img)
            commands::raw_create_image,
            commands::acquisition_manifest::recheck_acquisition_manifest,
            commands::raw_cancel_export,
            // L01 export commands (pure-Rust writer)
            commands::l01_create_image,
            commands::l01_cancel_export,
            commands::l01_estimate_size,
            // AFF4 export commands (pure-Rust writer)
            commands::aff4_create_image,
            commands::aff4_cancel_export,
            // Source-aware hashing
            commands::hash_source,
            commands::artifact_extract_source,
            // =====================================================================
            // REVIEW commands (viewers, reports, search, analysis, processed DBs)
            // =====================================================================
            // Search commands (Tantivy full-text search)
            commands::search_open_index,
            commands::search_close_index,
            commands::search_control_index,
            commands::search_delete_index,
            commands::search_get_stats,
            commands::search_index_container,
            commands::search_index_all,
            commands::search_rebuild_index,
            commands::search_query,
            commands::search_export_results,
            search::mail_store::examine_mail,
            search::forensic::examine_artifact,
            search::ocr::pdf_page_open,
            search::ocr::pdf_page_recognize,
            search::ocr::pdf_page_cancel,
            search::ocr::pdf_page_status,
            search::ocr::pdf_page_text,
            search::page_search::search_recognized_pages,
            // Deduplication commands
            commands::dedup_analyze,
            commands::dedup_enrich_hashes,
            commands::dedup_export_csv,
            // Project merge commands
            commands::project_merge_analyze,
            commands::project_merge_execute,
            // Viewer commands
            commands::viewer_read_chunk,
            commands::viewer_detect_type,
            commands::viewer_detect_type_source,
            commands::viewer_parse_header,
            commands::viewer_parse_header_source,
            commands::viewer_analyze_path,
            commands::viewer_analyze_source,
            commands::viewer_read_text,
            commands::viewer_read_text_source,
            commands::viewer_get_binary_info,
            commands::viewer_get_binary_info_source,
            commands::viewer_read_binary_base64,
            commands::viewer_read_binary_source_base64,
            commands::viewer_read_binary_base64_chunk,
            commands::viewer_read_binary_source_base64_chunk,
            // Project advanced commands (recovery, backup)
            commands::project_create_backup,
            commands::project_create_version,
            commands::project_list_versions,
            commands::project_check_recovery,
            commands::project_recover_autosave,
            commands::project_clear_autosave,
            commands::project_check_health,
            // Report generation commands
            report::commands::generate_report,
            report::commands::write_report_package,
            report::commands::preview_report,
            report::commands::get_output_formats,
            report::commands::export_report_json,
            report::commands::import_report_json,
            report::commands::extract_evidence_from_containers,
            report::commands::extract_report_evidence_from_project_db,
            report::commands::create_evidence_from_container,
            report::commands::get_report_template,
            report::commands::export_evidence_collection,
            // AI commands
            report::commands::ai_commands::is_ai_available,
            report::commands::ai_commands::get_ai_providers,
            report::commands::ai_commands::generate_ai_narrative,
            report::commands::ai_commands::check_ollama_connection,
            // Processed database commands
            processed::commands::scan_processed_databases,
            processed::commands::get_processed_db_details,
            processed::commands::get_axiom_case_info,
            processed::commands::get_axiom_artifact_categories,
            processed::commands::get_cellebrite_case_info,
            processed::commands::get_cellebrite_artifact_categories,
            processed::commands::get_autopsy_case_info,
            processed::commands::get_autopsy_artifact_categories,
            // Document/viewer commands
            viewer::document::commands::document_read,
            viewer::document::commands::document_read_source,
            viewer::document::commands::document_get_metadata,
            viewer::document::commands::document_get_metadata_source,
            viewer::document::commands::detect_content_format,
            viewer::document::commands::detect_content_format_source,
            viewer::document::commands::spreadsheet_info,
            viewer::document::commands::spreadsheet_info_source,
            viewer::document::commands::spreadsheet_read_sheet,
            viewer::document::commands::spreadsheet_read_sheet_source,
            viewer::document::commands::email_parse_eml,
            viewer::document::commands::email_parse_eml_source,
            viewer::document::commands::email_parse_mbox,
            viewer::document::commands::email_parse_mbox_source,
            viewer::document::commands::email_parse_msg,
            viewer::document::commands::email_parse_msg_source,
            viewer::document::commands::pst_get_folders,
            viewer::document::commands::pst_get_folders_source,
            viewer::document::commands::pst_get_messages,
            viewer::document::commands::pst_get_messages_source,
            viewer::document::commands::pst_get_message_detail,
            viewer::document::commands::pst_get_message_detail_source,
            viewer::document::commands::plist_read,
            viewer::document::commands::plist_read_source,
            viewer::document::commands::exif_extract,
            viewer::document::commands::exif_extract_source,
            viewer::document::commands::binary_analyze,
            viewer::document::commands::binary_analyze_source,
            viewer::document::commands::registry_get_info,
            viewer::document::commands::registry_get_info_source,
            viewer::document::commands::registry_get_subkeys,
            viewer::document::commands::registry_get_subkeys_source,
            viewer::document::commands::registry_get_key_info,
            viewer::document::commands::registry_get_key_info_source,
            viewer::document::commands::database_get_info,
            viewer::document::commands::database_get_info_source,
            viewer::document::commands::database_get_table_schema,
            viewer::document::commands::database_get_table_schema_source,
            viewer::document::commands::database_query_table,
            viewer::document::commands::database_query_table_source,
            viewer::document::commands::office_read_document,
            viewer::document::commands::office_read_document_source,
            // Workspace profile commands
            commands::project_extended::profile_list,
            commands::project_extended::profile_get,
            commands::project_extended::profile_get_active,
            commands::project_extended::profile_set_active,
            commands::project_extended::profile_add,
            commands::project_extended::profile_update,
            commands::project_extended::profile_delete,
            commands::project_extended::profile_clone,
            commands::project_extended::profile_export,
            commands::project_extended::profile_import,
            // Template commands
            commands::project_extended::template_list,
            commands::project_extended::template_get,
            commands::project_extended::template_apply,
            commands::project_extended::template_create_from_project,
            commands::project_extended::template_export,
            commands::project_extended::template_import,
            commands::project_extended::template_delete,
            // Timeline visualization commands
            commands::project_extended::timeline_compute_visualization,
            commands::project_extended::timeline_export,
            commands::project_extended::timeline_export_json,
            // Project comparison commands
            commands::project_extended::project_compare,
            commands::project_extended::project_merge,
            commands::project_extended::project_sync_bookmarks,
            commands::project_extended::project_sync_notes,
        ])
        .on_window_event(common_window_event)
        .build(context)
        .expect("error while building tauri application")
        .run(common_run_event);
}

// =============================================================================
// Acquire Build (acquisition + hashing + drive ops — no viewers/reports/search)
// Always compiled so both edition binaries can call it.
// =============================================================================

pub fn run_acquire(context: tauri::Context) {
    let run_start = std::time::Instant::now();
    info!("Tauri run() started (acquire build)");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .menu(menu::build_menu)
        .on_menu_event(menu::handle_menu_event)
        .setup(move |app| common_setup(app, run_start))
        .invoke_handler(tauri::generate_handler![
            // =====================================================================
            // SHARED commands (same as in full build)
            // =====================================================================
            // Container commands (V1)
            commands::logical_info,
            commands::logical_info_fast,
            commands::get_stored_hashes_only,
            commands::container_read_entry_chunk,
            commands::container_extract_entry_to_temp,
            commands::ad1_hash_segments,
            // Container commands (V2)
            commands::container_get_root_children_v2,
            commands::container_get_children_at_addr_v2,
            commands::container_get_item_metadata_v2,
            commands::container_get_items_metadata_v2,
            commands::container_get_status_v2,
            commands::container_get_info_v2,
            // Lazy loading commands
            commands::lazy_get_container_summary,
            commands::lazy_get_root_children,
            commands::lazy_get_children,
            commands::lazy_get_settings,
            commands::lazy_update_settings,
            // Archive commands (inspection only)
            commands::archive::metadata::archive_get_tree,
            commands::archive::metadata::archive_get_metadata,
            commands::archive::extraction::archive_extract_entry,
            commands::archive::extraction::archive_read_entry_chunk,
            commands::archive::nested::nested_archive_read_entry_chunk,
            commands::archive::nested::nested_container_get_tree,
            commands::archive::nested::nested_container_get_info,
            commands::archive::nested::nested_container_clear_cache,
            // UFED commands
            commands::ufed::ufed_info,
            commands::ufed::ufed_info_fast,
            commands::ufed::ufed_verify,
            commands::ufed::ufed_get_stats,
            commands::ufed::ufed_extract,
            // EWF/E01 verify
            commands::e01_v3_verify,
            commands::ad1_verify_embedded,
            commands::evidence_segment_inventory,
            // RAW verify
            commands::raw_verify,
            // VFS commands
            commands::vfs_mount_image,
            commands::vfs_list_dir,
            commands::vfs_read_file,
            commands::vfs_export_file,
            commands::vfs_export_ntfs_tree,
            commands::vfs_export_verified,
            commands::vfs_export_status,
            commands::vfs_close_container,
            commands::vfs_clear_pool,
            // Hash commands
            commands::batch_hash,
            commands::hash_queue_pause,
            commands::hash_queue_stop,
            commands::hash_queue_resume,
            commands::hash_queue_clear_completed,
            commands::hash_container_segments,
            // System commands
            commands::get_system_stats,
            commands::cleanup_preview_cache,
            commands::write_text_file,
            commands::read_text_file,
            commands::get_audit_log_path,
            commands::read_audit_log,
            commands::get_project_audit_log_path,
            commands::read_project_audit_log,
            commands::list_drives,
            commands::check_path_writable,
            commands::remount_read_only,
            commands::restore_mount,
            commands::get_current_username,
            commands::get_hostname,
            commands::get_app_version,
            commands::get_system_health_report,
            commands::collect_support_logs,
            commands::check_full_disk_access,
            commands::open_full_disk_access_settings,
            // Portable mode commands
            commands::portable::portable_get_status,
            commands::portable::portable_ensure_dirs,
            // Device / privilege commands
            commands::device::check_privilege,
            commands::device::get_device_size,
            commands::device::list_physical_disks,
            commands::device::request_elevation,
            commands::device::read_raw_device,
            // Memory capture commands
            commands::memory_capture::memory_capture_info,
            commands::memory_capture::memory_capture,
            commands::memory_capture::memory_capture_cancel,
            // Triage collection commands
            commands::triage::triage_get_profiles,
            commands::triage::triage_collect,
            commands::triage::triage_cancel,
            // Companion file commands
            commands::companion::write_companion_file,
            commands::companion::read_companion_file,
            commands::companion::find_companion_file,
            commands::companion::scan_for_acquisitions,
            // Analysis commands
            commands::read_file_bytes,
            // Discovery commands
            commands::path_exists,
            commands::path_is_directory,
            commands::list_directory,
            commands::discover_evidence_files,
            commands::scan_directory,
            commands::scan_directory_recursive,
            commands::scan_directory_streaming,
            commands::create_folders_from_template,
            commands::create_directory,
            // Database commands (app-level)
            commands::db_get_or_create_session,
            commands::db_get_recent_sessions,
            commands::db_get_last_session,
            commands::db_upsert_file,
            commands::db_get_files_for_session,
            commands::db_get_file_by_path,
            commands::db_insert_hash,
            commands::db_get_hashes_for_file,
            commands::db_get_latest_hash,
            commands::db_insert_verification,
            commands::db_get_verifications_for_file,
            commands::db_save_open_tabs,
            commands::db_get_open_tabs,
            commands::db_set_setting,
            commands::db_get_setting,
            // Project database commands (.ffxdb) — core
            commands::project_db_open,
            commands::project_db_close,
            commands::project_db_is_open,
            commands::project_db_path,
            commands::project_db_get_stats,
            commands::project_db_recover_annotations,
            commands::project_db_insert_activity,
            commands::project_db_query_activities,
            commands::project_db_count_activities,
            commands::project_db_upsert_session,
            commands::project_db_get_sessions,
            commands::project_db_end_session,
            commands::project_db_upsert_user,
            commands::project_db_get_users,
            commands::project_db_upsert_evidence_file,
            commands::project_db_batch_upsert_evidence_files,
            commands::project_db_get_evidence_files,
            commands::project_db_get_evidence_file_by_path,
            commands::project_db_insert_hash,
            commands::project_db_hash_source_and_insert,
            commands::project_db_get_hashes_for_file,
            commands::project_db_get_hashes_for_source,
            commands::project_db_summarize_hashes_by_algorithm,
            commands::project_db_get_latest_hash,
            commands::project_db_get_latest_hash_for_source,
            commands::project_db_lookup_hash_by_path,
            commands::project_db_insert_verification,
            commands::project_db_get_verifications_for_hash,
            commands::project_db_summarize_verifications_by_result,
            commands::project_db_upsert_artifact,
            commands::project_db_get_artifact,
            commands::project_db_list_artifacts,
            commands::project_db_list_artifacts_for_evidence,
            commands::project_db_list_artifacts_by_category,
            commands::project_db_summarize_artifacts_by_category,
            commands::project_db_summarize_artifacts_by_evidence,
            commands::project_db_summarize_artifacts_by_extractor,
            commands::project_db_extract_artifact_source,
            commands::project_db_collect_system_identity_sources,
            commands::project_db_collect_binary_artifact_sources,
            commands::project_db_get_source_analysis,
            commands::project_db_list_source_analyses,
            commands::project_db_summarize_source_analyses_by_category,
            commands::project_db_analyze_source_and_insert,
            commands::project_db_set_ui_state,
            commands::project_db_get_ui_state,
            // Project database — export history
            commands::project_db_insert_export,
            commands::project_db_update_export,
            commands::project_db_get_exports,
            commands::project_db_delete_export,
            // Project database — COC items
            commands::project_db_insert_coc_item,
            commands::project_db_upsert_coc_item,
            commands::project_db_sync_coc_items,
            commands::project_db_get_coc_items,
            commands::project_db_delete_coc_item,
            // Project database — COC immutability
            commands::project_db_lock_coc_item,
            commands::project_db_amend_coc_item,
            commands::project_db_get_coc_amendments,
            commands::project_db_get_coc_audit_log,
            commands::project_db_insert_coc_audit_entry,
            // Project database — COC transfers
            commands::project_db_upsert_coc_transfer,
            commands::project_db_get_coc_transfers,
            commands::project_db_get_all_coc_transfers,
            commands::project_db_delete_coc_transfer,
            // Project database — evidence collections
            commands::project_db_upsert_evidence_collection,
            commands::project_db_get_evidence_collections,
            commands::project_db_delete_evidence_collection,
            commands::project_db_get_evidence_collection_by_id,
            commands::project_db_export_evidence_collection_package,
            commands::project_db_import_evidence_collection_package,
            commands::project_db_update_evidence_collection_status,
            // Project database — collected items
            commands::project_db_upsert_collected_item,
            commands::project_db_get_collected_items,
            commands::project_db_get_all_collected_items,
            commands::project_db_delete_collected_item,
            // Project database — evidence data alternatives
            commands::project_db_upsert_evidence_data_alternative,
            commands::project_db_get_evidence_data_alternatives,
            commands::project_db_get_evidence_data_alternatives_by_file,
            commands::project_db_delete_evidence_data_alternative,
            commands::project_db_delete_evidence_data_alternatives_for_item,
            // Project database — FTS + utilities
            commands::project_db_integrity_check,
            commands::project_db_wal_checkpoint,
            commands::project_db_backup,
            commands::project_db_vacuum,
            commands::project_db_upsert_form_submission,
            commands::project_db_get_form_submission,
            commands::project_db_list_form_submissions,
            commands::project_db_delete_form_submission,
            // Project commands
            commands::project_get_default_path,
            commands::project_check_exists,
            commands::project_save,
            commands::project_load,
            // Export command (unified copy/export)
            commands::export_files,
            commands::cancel_export,
            // Window management
            menu::new_window,
            menu::get_window_labels,
            menu::set_project_menu_state,
            commands::mark_startup_ready,
            // =====================================================================
            // ACQUIRE-specific commands
            // =====================================================================
            // Archive creation commands (sevenzip-ffi)
            commands::create_7z_archive,
            commands::archive::tools::test_7z_archive,
            commands::estimate_archive_size,
            commands::cancel_archive_creation,
            commands::archive::tools::repair_7z_archive,
            commands::archive::tools::validate_7z_archive,
            commands::archive::tools::get_last_archive_error,
            commands::archive::tools::clear_last_archive_error,
            commands::archive::tools::encrypt_data_native,
            commands::archive::tools::decrypt_data_native,
            commands::archive::tools::extract_split_7z_archive,
            commands::archive::tools::compress_to_lzma,
            commands::archive::tools::decompress_lzma,
            commands::archive::tools::compress_to_lzma2,
            commands::archive::tools::decompress_lzma2,
            // EWF/E01 export commands (libewf-ffi)
            commands::ewf_get_version,
            commands::ewf_create_image,
            commands::ewf_cancel_export,
            commands::ewf_read_image_info,
            // Raw disk image export commands (.dd/.img)
            commands::raw_create_image,
            commands::acquisition_manifest::recheck_acquisition_manifest,
            commands::raw_cancel_export,
            // L01 export commands (pure-Rust writer)
            commands::l01_create_image,
            commands::l01_cancel_export,
            commands::l01_estimate_size,
            // AFF4 export commands (pure-Rust writer)
            commands::aff4_create_image,
            commands::aff4_cancel_export,
            // Source-aware hashing and artifact extraction
            commands::hash_source,
            commands::artifact_extract_source,
        ])
        .on_window_event(common_window_event)
        .build(context)
        .expect("error while building tauri application")
        .run(common_run_event);
}
