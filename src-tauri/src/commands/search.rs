// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for the full-text search engine.
//!
//! Provides commands for:
//! - Opening/closing search indexes (linked to project lifecycle)
//! - Indexing individual containers or all evidence
//! - Executing searches with filters
//! - Managing the index (rebuild, stats, delete)

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::Emitter;
use tracing::info;

use crate::search;
use crate::search::indexer::{IndexPhase, IndexProgress, IndexingState};
use crate::search::query::{SearchOptions, SearchResults};
use crate::search::IndexStats;

fn window_index_state(window: tauri::Window, idx: &search::SearchIndex) -> IndexingState {
    let closed = idx.closed.clone();
    IndexingState::with_progress(move |progress| {
        if !closed.load(Ordering::Acquire) {
            let _ = window.emit_to(window.label(), "search-index-progress", progress);
        }
    })
}

#[tauri::command]
pub async fn search_control_index(window: tauri::Window, action: String) -> Result<(), String> {
    let index = search::get_search_index(window.label()).ok_or("No open project index")?;
    tauri::async_runtime::spawn_blocking(move || index.control_job(&action))
        .await
        .map_err(|error| format!("Index control failed: {error}"))?
}

// =============================================================================
// Index Lifecycle Commands
// =============================================================================

/// Open or create a search index for the current project.
///
/// Called when a project is opened. The index is stored at `<ffxdb_path>-index/`.
#[tauri::command]
pub async fn search_open_index(
    window: tauri::Window,
    #[allow(non_snake_case)] ffxdbPath: String,
) -> Result<IndexStats, String> {
    let label = window.label().to_string();

    tauri::async_runtime::spawn_blocking(move || {
        let t0 = std::time::Instant::now();
        let index_dir = search::index_path_from_ffxdb(&ffxdbPath);
        let idx = search::SearchIndex::open_or_create(&index_dir)?;
        let stats = idx
            .stats()
            .map_err(|err| format!("Search statistics failed: {err}"))?;
        search::set_search_index(&label, Arc::new(idx));
        info!(
            "Search index opened for window '{}' at {:?} (took {:?})",
            label,
            index_dir,
            t0.elapsed()
        );
        Ok(stats)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Close the search index for the current window.
///
/// Called when a project is closed or the window is destroyed.
#[tauri::command]
pub async fn search_close_index(window: tauri::Window) -> Result<(), String> {
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || search::remove_search_index(&label))
        .await
        .map_err(|err| format!("Closing search index failed: {err}"))?;
    Ok(())
}

/// Delete the search index entirely and recreate an empty one.
#[tauri::command]
pub async fn search_delete_index(
    window: tauri::Window,
    #[allow(non_snake_case)] ffxdbPath: String,
) -> Result<(), String> {
    let label = window.label().to_string();

    // Remove current index
    search::remove_search_index(&label);

    tauri::async_runtime::spawn_blocking(move || {
        let index_dir = search::index_path_from_ffxdb(&ffxdbPath);
        if index_dir.exists() {
            std::fs::remove_dir_all(&index_dir)
                .map_err(|e| format!("Failed to delete index: {}", e))?;
        }
        info!("Search index deleted at {:?}", index_dir);
        Ok(())
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Get statistics about the current search index.
#[tauri::command]
pub async fn search_get_stats(window: tauri::Window) -> Result<IndexStats, String> {
    let label = window.label().to_string();
    let idx = search::get_search_index(&label).ok_or("No search index open for this window")?;
    tauri::async_runtime::spawn_blocking(move || idx.stats())
        .await
        .map_err(|err| format!("Task failed: {err}"))?
        .map_err(|err| format!("Search statistics failed: {err}"))
}

// =============================================================================
// Indexing Commands
// =============================================================================

/// Index a single container file into the search index.
///
/// Runs in the background and emits progress events.
#[tauri::command]
pub async fn search_index_container(
    window: tauri::Window,
    #[allow(non_snake_case)] containerPath: String,
    #[allow(non_snake_case)] indexContent: bool,
) -> Result<u64, String> {
    let label = window.label().to_string();
    let idx = search::get_search_index(&label).ok_or("No search index open for this window")?;

    let window_clone = window.clone();
    let container = containerPath.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let state = idx.begin_job(window_index_state(window_clone.clone(), &idx))?;
        if state.is_cancelled() {
            return Err("Indexing cancelled".into());
        }

        // Emit initial progress
        let _ = window_clone.emit_to(
            window_clone.label(),
            "search-index-progress",
            state.progress(&container, IndexPhase::Scanning, ""),
        );

        // Delete existing entries for this container (re-index)
        idx.delete_container(&container)?;
        idx.commit()?;

        let mut issues = Vec::new();
        let mut read_warnings = Vec::new();
        let result = search::indexer::index_with_issues(
            &idx,
            &container,
            indexContent,
            &state,
            &mut issues,
            &mut read_warnings,
        );
        idx.commit()?;
        issues.extend(read_warnings);

        if state.is_cancelled() {
            return Err("Indexing cancelled".into());
        }
        // Emit done
        let _ = window_clone.emit_to(
            window_clone.label(),
            "search-index-progress",
            state.progress(&container, IndexPhase::Done, ""),
        );

        if !issues.is_empty() {
            return Err(format!("Partial index. {}", issues.join(" · ")));
        }
        Ok(result)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Index all containers at once.
///
/// Takes an array of container file paths and indexes them sequentially
/// with progress events for the overall operation. None means the existing
/// commit was reused. A replacement may have the same number of documents.
#[tauri::command]
pub async fn search_index_all(
    window: tauri::Window,
    #[allow(non_snake_case)] containerPaths: Vec<String>,
    #[allow(non_snake_case)] indexContent: bool,
) -> Result<Option<u64>, String> {
    let label = window.label().to_string();
    let idx = search::get_search_index(&label).ok_or("No search index open for this window")?;

    let window_clone = window.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let state = idx.begin_job(window_index_state(window_clone.clone(), &idx))?;
        if state.is_cancelled() {
            return Err("Indexing cancelled".into());
        }
        let stamp = search::inventory::inventory(&containerPaths, indexContent);
        if !(indexContent && search::indexer::checkpoint::saved(&idx) > 0)
            && stamp
                .as_deref()
                .is_some_and(|revision| idx.matches_inventory(revision))
        {
            return Ok(None);
        }
        // A changed inventory can also mean evidence was removed. Replace
        // the prior set so those hits cannot survive a rescan.
        let result = search::indexer::upgrade::update_or_rebuild(
            &idx,
            &containerPaths,
            indexContent,
            &state,
        );

        // The worker makes the last cancellation check before committing.
        // A late control request cannot undo a completed commit.
        let _ = window_clone.emit_to(
            window_clone.label(),
            "search-index-progress",
            IndexProgress {
                resumed: state.resumed.load(Ordering::Relaxed),
                checkpoint_error: state.checkpoint_error.load(Ordering::Relaxed),
                container_path: String::new(),
                phase: IndexPhase::Done,
                files_indexed: state.files_indexed.load(Ordering::Relaxed),
                files_total: state.files_total.load(Ordering::Relaxed),
                content_extracted: state.content_extracted.load(Ordering::Relaxed),
                current_file: String::new(),
                percent: 100.0,
            },
        );

        result.map(Some)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Rebuild the entire search index from scratch.
#[tauri::command]
pub async fn search_rebuild_index(
    window: tauri::Window,
    #[allow(non_snake_case)] containerPaths: Vec<String>,
    #[allow(non_snake_case)] indexContent: bool,
) -> Result<u64, String> {
    let label = window.label().to_string();
    let idx = search::get_search_index(&label).ok_or("No search index open for this window")?;

    let window_clone = window.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let state = idx.begin_job(window_index_state(window_clone.clone(), &idx))?;
        if state.is_cancelled() {
            return Err("Indexing cancelled".into());
        }

        let _ = window_clone.emit_to(
            window_clone.label(),
            "search-index-progress",
            IndexProgress {
                resumed: state.resumed.load(Ordering::Relaxed),
                checkpoint_error: state.checkpoint_error.load(Ordering::Relaxed),
                container_path: String::new(),
                phase: IndexPhase::Scanning,
                files_indexed: 0,
                files_total: 0,
                content_extracted: 0,
                current_file: "Rebuilding index...".to_string(),
                percent: 0.0,
            },
        );

        let result = search::indexer::rebuild_index(&idx, &containerPaths, indexContent, &state);

        let _ = window_clone.emit_to(
            window_clone.label(),
            "search-index-progress",
            IndexProgress {
                resumed: state.resumed.load(Ordering::Relaxed),
                checkpoint_error: state.checkpoint_error.load(Ordering::Relaxed),
                container_path: String::new(),
                phase: IndexPhase::Done,
                files_indexed: state.files_indexed.load(Ordering::Relaxed),
                files_total: state.files_total.load(Ordering::Relaxed),
                content_extracted: state.content_extracted.load(Ordering::Relaxed),
                current_file: String::new(),
                percent: 100.0,
            },
        );

        result
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

// =============================================================================
// Search Commands
// =============================================================================

/// Execute a search query against the index.
#[tauri::command]
pub async fn search_query(
    window: tauri::Window,
    options: SearchOptions,
) -> Result<SearchResults, String> {
    let label = window.label().to_string();
    let idx = search::get_search_index(&label).ok_or("No search index open for this window")?;

    tauri::async_runtime::spawn_blocking(move || search::query::search(&idx, &options))
        .await
        .map_err(|e| format!("Task failed: {}", e))?
}

/// Write every indexed evidence match from the displayed search.
#[tauri::command]
pub async fn search_export_results(
    window: tauri::Window,
    options: SearchOptions,
    destination: std::path::PathBuf,
    snapshot: String,
) -> Result<search::export::ExportReceipt, String> {
    let idx = search::get_search_index(window.label()).ok_or("No open project index")?;
    tauri::async_runtime::spawn_blocking(move || {
        search::export::export_results(&idx, options, &destination, Some(&snapshot))
    })
    .await
    .map_err(|e| format!("Export task failed: {e}"))?
}
