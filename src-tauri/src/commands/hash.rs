// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Parallel batch hashing operations for multiple files.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::Emitter;
use tracing::{debug, info, instrument, warn};

use crate::common::health::QUEUE_METRICS;
pub use crate::services::hashing::batch::BatchFileInput;
use crate::services::hashing::batch::{
    hash_batch_file, progress_counter_value, validate_batch_hash_request,
};
use crate::services::hashing::scheduling::{
    classify_storage, resolve_batch_hash_concurrency, StorageClass,
};
pub(crate) use crate::services::hashing::source::open_hash_source;
use crate::services::hashing::source::{
    validate_hash_source_field, validate_hash_source_request, MAX_HASH_SOURCE_FIELD_CHARS,
};
pub use crate::services::hashing::source::{HashSourceInput, HashSourceProgress, HashSourceResult};

// Batch hashing result for a single file
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchHashResult {
    pub path: String,
    pub algorithm: String,
    pub hash: Option<String>,
    pub error: Option<String>,
    pub duration_ms: Option<u64>,
    pub throughput_mbs: Option<f64>,
    /// Storage classification of the file's drive (e.g., "Internal SSD", "Removable")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_kind: Option<String>,
}

// Progress update for batch hashing - includes hash result when completed
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub path: String,
    pub status: String, // "started", "progress", "completed", "error"
    pub percent: f64,
    pub files_completed: usize,
    pub files_total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    // Decompression progress (for E01/compressed containers)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunks_processed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunks_total: Option<usize>,
}

/// Hash a local file or supported container entry through the common
/// byte-source layer.
#[tauri::command]
pub async fn hash_source(
    source: HashSourceInput,
    algorithm: String,
    app: tauri::AppHandle,
) -> Result<HashSourceResult, String> {
    let canonical_algorithm = validate_hash_source_request(&source, &algorithm)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::hashing::source::hash_source(source, canonical_algorithm, |event| {
            let _ = app.emit("hash-source-progress", event);
        })
    })
    .await
    .map_err(|e| format!("Internal hash source error: {e}"))?
}

/// Spawn a progress reporter thread that periodically emits batch-progress events.
///
/// Emits an immediate 0% event, then polls with adaptive frequency based on
/// batch size. Uses a 3-second heartbeat (1-second during startup) to prove
/// the operation is alive. For large batches (>50 files), the poll interval
/// and minimum percent change are increased to reduce IPC flood on Windows.
fn spawn_progress_reporter(
    app: tauri::Window,
    path: String,
    idx: usize,
    num_files: usize,
    progress_current: Arc<std::sync::atomic::AtomicUsize>,
    progress_total: Arc<std::sync::atomic::AtomicUsize>,
    done_flag: Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut last_percent_key = 0u32;
        let mut last_emit = std::time::Instant::now();
        let heartbeat_interval = std::time::Duration::from_secs(3);
        let startup_heartbeat = std::time::Duration::from_secs(1);

        // Adaptive progress: larger batches use longer intervals and coarser steps
        // to avoid flooding the Tauri IPC bridge on Windows
        let poll_interval_ms: u64 = if num_files > 50 {
            2000
        } else if num_files > 10 {
            1000
        } else {
            250
        };
        let min_percent_change: u32 = if num_files > 50 {
            10
        } else if num_files > 10 {
            6
        } else {
            1
        };

        // Emit immediate 0% so the UI shows activity right away
        let _ = app.emit_to(
            app.label(),
            "batch-progress",
            BatchProgress {
                path: path.clone(),
                status: "progress".to_string(),
                percent: 0.0,
                files_completed: idx,
                files_total: num_files,
                hash: None,
                algorithm: None,
                error: None,
                chunks_processed: Some(0),
                chunks_total: None,
            },
        );

        loop {
            std::thread::sleep(std::time::Duration::from_millis(poll_interval_ms));
            if done_flag.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let current = progress_current.load(std::sync::atomic::Ordering::Relaxed);
            let total = progress_total.load(std::sync::atomic::Ordering::Relaxed);

            if total > 1 {
                let percent_f64 = (current as f64 / total as f64) * 100.0;
                let percent_key = (percent_f64 * 2.0) as u32; // 0.5% steps

                let should_emit = percent_key >= last_percent_key + min_percent_change
                    || last_emit.elapsed() >= heartbeat_interval;

                if should_emit {
                    let _ = app.emit_to(
                        app.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path.clone(),
                            status: "progress".to_string(),
                            percent: percent_f64.min(100.0),
                            files_completed: idx,
                            files_total: num_files,
                            hash: None,
                            algorithm: None,
                            error: None,
                            chunks_processed: Some(current),
                            chunks_total: Some(total),
                        },
                    );
                    last_percent_key = percent_key;
                    last_emit = std::time::Instant::now();
                }
            } else {
                // Total not yet set — still emit heartbeat so frontend knows we're alive
                // Use shorter interval during startup (file open phase)
                if last_emit.elapsed() >= startup_heartbeat {
                    let _ = app.emit_to(
                        app.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path.clone(),
                            status: "progress".to_string(),
                            percent: 0.0,
                            files_completed: idx,
                            files_total: num_files,
                            hash: None,
                            algorithm: None,
                            error: None,
                            chunks_processed: None,
                            chunks_total: None,
                        },
                    );
                    last_emit = std::time::Instant::now();
                }
            }
        }
    })
}

/// Summary of drive detection results emitted as `"batch-drive-info"` event.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchDriveInfo {
    drives: Vec<DriveDetection>,
    total_files: usize,
}

/// Per-drive detection result within a batch hash operation.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DriveDetection {
    mount_point: String,
    storage_class: String,
    concurrency: usize,
    file_count: usize,
}

/// Hash multiple files in parallel with storage-aware scheduling.
///
/// Detects the storage type (SSD, HDD, NVMe, RAID, NAS, removable) for each
/// file and creates per-drive semaphores with optimized concurrency limits.
/// Files on different drives hash in parallel independently; files on the same
/// drive are limited to prevent I/O thrashing.
///
/// Optional `concurrency_overrides` map lets the frontend pass user-configured
/// per-storage-class concurrency limits. Keys are storage class keys (e.g.
/// "ssd", "hdd", "nvme", "raid", "network", "removable", "unknown").
/// Value 0 means "use default". Missing keys also use default.
#[tauri::command]
#[instrument(skip(files, window), fields(num_files = files.len(), algorithm = %algorithm))]
pub async fn batch_hash(
    files: Vec<BatchFileInput>,
    algorithm: String,
    concurrency_overrides: Option<HashMap<String, usize>>,
    window: tauri::Window,
) -> Result<Vec<BatchHashResult>, String> {
    let cmd_start = std::time::Instant::now();
    debug!("batch_hash command started");

    let num_files = files.len();
    info!("Starting parallel batch hash");
    if num_files == 0 {
        return Ok(Vec::new());
    }
    let (display_algorithm, worker_algorithm, overrides) =
        validate_batch_hash_request(&files, &algorithm, concurrency_overrides)?;

    let queue = crate::services::hashing::queue::begin(window.label())?;

    // ── Drive detection ────────────────────────────────────────────────
    // Detect the storage type for each file and create per-drive semaphores.
    // Files on different drives can hash in parallel independently; files on
    // the same drive are limited to the drive's optimal concurrency.
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let sysinfo_disk_count = disks.iter().count();
    if sysinfo_disk_count == 0 {
        warn!(
            "sysinfo::Disks returned 0 disks — drive detection will use fallback heuristics. \
             This may indicate a permissions issue or an unsupported Windows configuration."
        );
    } else {
        debug!(sysinfo_disk_count, "sysinfo::Disks enumerated successfully");
    }
    let mut drive_classes: HashMap<String, StorageClass> = HashMap::new();
    let mut file_mounts: Vec<String> = Vec::with_capacity(num_files);
    let mut file_drive_labels: Vec<String> = Vec::with_capacity(num_files);

    for file in &files {
        let (class, mount) = classify_storage(&file.path, &disks);
        file_drive_labels.push(class.label().to_string());
        file_mounts.push(mount.clone());
        drive_classes.entry(mount).or_insert(class);
    }

    // Create per-drive semaphores with storage-appropriate concurrency
    let drive_semaphores: Arc<HashMap<String, Arc<tokio::sync::Semaphore>>> = Arc::new(
        drive_classes
            .iter()
            .map(|(mount, class)| {
                let concurrency = resolve_batch_hash_concurrency(*class, &overrides).min(num_files);
                (
                    mount.clone(),
                    Arc::new(tokio::sync::Semaphore::new(concurrency)),
                )
            })
            .collect(),
    );

    for (mount, class) in &drive_classes {
        let effective = resolve_batch_hash_concurrency(*class, &overrides);
        info!(
            mount = %mount,
            storage = class.label(),
            concurrency = effective,
            files_on_drive = file_mounts.iter().filter(|m| *m == mount).count(),
            "Drive detected for hash scheduling"
        );
    }

    // Emit drive detection summary to frontend
    let _ = window.emit_to(
        window.label(),
        "batch-drive-info",
        BatchDriveInfo {
            drives: drive_classes
                .iter()
                .map(|(mount, class)| {
                    let effective = resolve_batch_hash_concurrency(*class, &overrides);
                    DriveDetection {
                        mount_point: mount.clone(),
                        storage_class: class.label().to_string(),
                        concurrency: effective,
                        file_count: file_mounts.iter().filter(|m| *m == mount).count(),
                    }
                })
                .collect(),
            total_files: num_files,
        },
    );

    debug!(
        elapsed_ms = cmd_start.elapsed().as_millis(),
        drives = drive_classes.len(),
        num_files,
        "Drive detection complete, spawning tasks"
    );

    // Spawn all file processing tasks
    let mut handles = Vec::with_capacity(num_files);

    // For large batches, skip per-file "queued" events to avoid flooding IPC
    // on Windows. Each emit() crosses the WebView bridge and can stall the UI.
    let emit_queued = num_files <= 20;

    let pins = Arc::new(crate::storage::sessions::manifest_pins(window.label())?);
    for (idx, file) in files.into_iter().enumerate() {
        let pins = pins.clone();
        let path = file.path.clone();
        let container_type = file.container_type.to_lowercase();
        let algo = worker_algorithm.clone();
        let display_algo = display_algorithm.clone();
        let app_clone = window.clone();
        let file_mount = file_mounts[idx].clone();
        let drive_label = file_drive_labels[idx].clone();
        let sems = drive_semaphores.clone();

        // Emit progress: queued (only for small batches to avoid IPC flood)
        if emit_queued {
            let _ = window.emit_to(
                window.label(),
                "batch-progress",
                BatchProgress {
                    path: path.clone(),
                    status: "queued".to_string(),
                    percent: 0.0,
                    files_completed: 0,
                    files_total: num_files,
                    hash: None,
                    algorithm: None,
                    error: None,
                    chunks_processed: None,
                    chunks_total: None,
                },
            );
        }

        let queue = queue.clone();
        let handle = tauri::async_runtime::spawn(async move {
            // Acquire per-drive semaphore permit (limits concurrent files on same drive)
            let sem = sems[&file_mount].clone();
            let _permit = match sem.acquire_owned().await {
                Ok(p) => p,
                Err(e) => {
                    let err_msg = format!("Semaphore error: {}", e);
                    let _ = app_clone.emit_to(
                        app_clone.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path.clone(),
                            status: "error".to_string(),
                            percent: 0.0,
                            files_completed: idx,
                            files_total: num_files,
                            hash: None,
                            algorithm: None,
                            error: Some(err_msg.clone()),
                            chunks_processed: None,
                            chunks_total: None,
                        },
                    );
                    return BatchHashResult {
                        path,
                        algorithm: display_algo,
                        hash: None,
                        error: Some(err_msg),
                        duration_ms: None,
                        throughput_mbs: None,
                        drive_kind: Some(drive_label.clone()),
                    };
                }
            };

            // Every task starts before the user can press Pause. Check only
            // after getting a drive slot and before reading the next file.
            while queue.paused() {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            if queue.stopped() {
                return BatchHashResult {
                    path,
                    algorithm: display_algo,
                    hash: None,
                    error: Some("Cancelled before verification started".into()),
                    duration_ms: None,
                    throughput_mbs: None,
                    drive_kind: Some(drive_label),
                };
            }

            debug!(idx = idx + 1, total = num_files, path = %path, "File started");

            // Emit progress: started
            let _ = app_clone.emit_to(
                app_clone.label(),
                "batch-progress",
                BatchProgress {
                    path: path.clone(),
                    status: "started".to_string(),
                    percent: 0.0,
                    files_completed: idx,
                    files_total: num_files,
                    hash: None,
                    algorithm: None,
                    error: None,
                    chunks_processed: None,
                    chunks_total: None,
                },
            );

            let path_for_hash = path.clone();
            let algo_for_hash = algo.clone();
            let container_for_hash = container_type.clone();
            let app_for_hash = app_clone.clone();
            let path_for_error = path.clone();
            let algo_for_error = display_algo.clone();
            let read_queue = queue.clone();

            // Run blocking hash in spawn_blocking
            let hash_result = tauri::async_runtime::spawn_blocking(move || {
                let blocking_start = std::time::Instant::now();
                debug!(path = %path_for_hash, "spawn_blocking started");

                let start_time = std::time::Instant::now();
                let file_size = std::fs::metadata(&path_for_hash).map(|m| m.len()).unwrap_or(0);
                debug!(idx = idx + 1, size_mb = file_size / 1024 / 1024, "Processing file");
                debug!(elapsed_ms = blocking_start.elapsed().as_millis(), "File metadata read");

                // Progress counters
                let progress_current = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let progress_total = Arc::new(std::sync::atomic::AtomicUsize::new(1)); // Start with 1 to avoid div by zero
                let done_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));

                // Spawn progress reporter thread
                let progress_thread = spawn_progress_reporter(
                    app_for_hash.clone(),
                    path_for_hash.clone(),
                    idx,
                    num_files,
                    progress_current.clone(),
                    progress_total.clone(),
                    done_flag.clone(),
                );

                info!(container_type = %container_for_hash, algorithm = %algo_for_hash, path = %path_for_hash, "[HASH-DIAG] About to start hashing");
                let _hash_start = std::time::Instant::now();
                let result = crate::services::acquisition::manifest::check_pin(&path_for_hash, &pins).and_then(|_| {
                    hash_batch_file(
                        &container_for_hash,
                        &path_for_hash,
                        &algo_for_hash,
                        &read_queue.closing,
                        |current, total| {
                            progress_total.store(
                                progress_counter_value(total),
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            progress_current.store(
                                progress_counter_value(current),
                                std::sync::atomic::Ordering::Relaxed,
                            );
                        },
                    )
                });

                // Stop progress thread
                done_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                let _ = progress_thread.join();

                let duration = start_time.elapsed();
                let duration_ms = duration.as_millis() as u64;
                let throughput_mbs = if duration_ms > 0 && file_size > 0 {
                    Some((file_size as f64 / (1024.0 * 1024.0)) / (duration_ms as f64 / 1000.0))
                } else {
                    None
                };

                (result, duration_ms, throughput_mbs)
            }).await;

            // Handle spawn_blocking failure (panics) — always emit error event
            let (result, duration_ms, throughput_mbs) = match hash_result {
                Ok(r) => r,
                Err(e) => {
                    let err_msg = format!("Internal hash error: {}", e);
                    debug!(error = %err_msg, "spawn_blocking failed");
                    let _ = app_clone.emit_to(
                        app_clone.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path_for_error.clone(),
                            status: "error".to_string(),
                            percent: 0.0,
                            files_completed: idx + 1,
                            files_total: num_files,
                            hash: None,
                            algorithm: None,
                            error: Some(err_msg.clone()),
                            chunks_processed: None,
                            chunks_total: None,
                        },
                    );
                    return BatchHashResult {
                        path: path_for_error,
                        algorithm: algo_for_error,
                        hash: None,
                        error: Some(err_msg),
                        duration_ms: None,
                        throughput_mbs: None,
                        drive_kind: Some(drive_label.clone()),
                    };
                }
            };

            // Closing can race with the last buffer or progress reporter join.
            // Never emit a success for a batch whose case has closed.
            let result = if queue.closing.load(Ordering::Acquire) {
                Err(crate::services::hashing::ewf::CANCELLED.to_string())
            } else {
                result
            };
            // Build result
            let batch_result = match result {
                Ok(hash) => {
                    info!(idx = idx + 1, path = %path, hash_prefix = %&hash[..8.min(hash.len())], algorithm = %algo, "[HASH-DIAG] File completed — emitting batch-progress completed");
                    let _ = app_clone.emit_to(
                        app_clone.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path.clone(),
                            status: "completed".to_string(),
                            percent: 100.0,
                            files_completed: idx + 1,
                            files_total: num_files,
                            hash: Some(hash.clone()),
                            algorithm: Some(display_algo.clone()),
                            error: None,
                            chunks_processed: None,
                            chunks_total: None,
                        },
                    );
                    BatchHashResult {
                        path,
                        algorithm: display_algo.clone(),
                        hash: Some(hash),
                        error: None,
                        duration_ms: Some(duration_ms),
                        throughput_mbs,
                        drive_kind: Some(drive_label.clone()),
                    }
                }
                Err(e) => {
                    info!(idx = idx + 1, path = %path, error = %e, "[HASH-DIAG] File error — emitting batch-progress error");
                    let _ = app_clone.emit_to(
                        app_clone.label(),
                        "batch-progress",
                        BatchProgress {
                            path: path.clone(),
                            status: "error".to_string(),
                            percent: 0.0,
                            files_completed: idx + 1,
                            files_total: num_files,
                            hash: None,
                            algorithm: None,
                            error: Some(e.clone()),
                            chunks_processed: None,
                            chunks_total: None,
                        },
                    );
                    BatchHashResult {
                        path,
                        algorithm: display_algo,
                        hash: None,
                        error: Some(e),
                        duration_ms: Some(duration_ms),
                        throughput_mbs: None,
                        drive_kind: Some(drive_label),
                    }
                }
            };

            batch_result
        });

        handles.push(handle);
    }

    // Wait for all tasks to complete and collect results
    let mut results = Vec::with_capacity(num_files);
    for handle in handles {
        match handle.await {
            Ok(result) => results.push(result),
            Err(e) => {
                // Extremely rare: the outer spawn itself panicked
                debug!(error = %e, "Outer task join error");
            }
        }
    }

    info!(num_files, results = results.len(), "Batch hash complete");
    Ok(results)
}

#[tauri::command]
pub async fn hash_queue_stop(window: tauri::Window) -> Result<(), String> {
    crate::services::hashing::queue::stop(window.label())
}

/// Pause pending files in the current window. Active reads finish.
#[tauri::command]
pub async fn hash_queue_pause(window: tauri::Window) -> Result<(), String> {
    crate::services::hashing::queue::set_paused(window.label(), true)
}

#[tauri::command]
pub async fn hash_queue_resume(window: tauri::Window) -> Result<(), String> {
    crate::services::hashing::queue::set_paused(window.label(), false)
}

#[tauri::command]
pub async fn hash_queue_clear_completed() -> Result<(), String> {
    // Reset the completed/failed counters while preserving active state
    let submitted = QUEUE_METRICS.jobs_submitted.load(Ordering::Relaxed);
    let completed = QUEUE_METRICS.jobs_completed.load(Ordering::Relaxed);
    let failed = QUEUE_METRICS.jobs_failed.load(Ordering::Relaxed);

    // Subtract completed+failed from submitted to keep only pending count accurate
    let pending = submitted.saturating_sub(completed + failed);
    QUEUE_METRICS
        .jobs_submitted
        .store(pending, Ordering::Relaxed);
    QUEUE_METRICS.jobs_completed.store(0, Ordering::Relaxed);
    QUEUE_METRICS.jobs_failed.store(0, Ordering::Relaxed);
    QUEUE_METRICS.bytes_processed.store(0, Ordering::Relaxed);
    QUEUE_METRICS.processing_time_ms.store(0, Ordering::Relaxed);

    info!(
        cleared_completed = completed,
        cleared_failed = failed,
        remaining_pending = pending,
        "Hash queue completed items cleared"
    );
    Ok(())
}

/// This is separate from hashing the physical AD1 segment bytes.
#[tauri::command]
pub async fn ad1_verify_embedded(path: String) -> Result<ffx_ad1::EmbeddedCheck, String> {
    validate_hash_source_field(Some(&path), "AD1 path", MAX_HASH_SOURCE_FIELD_CHARS)?;
    crate::services::acquisition::manifest::check_evidence(&path)?;
    tauri::async_runtime::spawn_blocking(move || ffx_ad1::verify_embedded(&path))
        .await
        .map_err(|error| error.to_string())?
}
