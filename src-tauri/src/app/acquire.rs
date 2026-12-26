// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::bootstrap::{common_run_event, common_setup, common_window_event};
use super::menu;
use crate::commands;
use tracing::info;

pub fn run_acquire(context: tauri::Context) {
    let run_start = std::time::Instant::now();
    info!("Tauri run() started (acquire build)");

    super::builder()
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
