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
//! `app/` wires the desktop runtime and the two command sets. `commands/`
//! adapts IPC payloads and progress events. `adapters/` connects format
//! crates to application facilities. `services/` owns hashing, acquisition
//! and verified export. `storage/` owns project I/O and SQLite sessions.
//! Shared paths and tracing live in `infrastructure/`. External Rust callers
//! keep the same module paths.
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
#[cfg(test)]
mod test_fixtures;

pub mod commands; // Tauri command handlers (organized by feature)
pub mod project; // Project file handling (.cffx)

// --- Review/Full only (viewers, reports, search, analysis, processed DBs) ---
#[cfg(feature = "flavor-review")]
pub mod activity_timeline; // Enhanced activity timeline and visualization
#[cfg(feature = "flavor-review")]
pub mod dedup; // File deduplication engine
#[cfg(feature = "flavor-review")]
pub mod processed; // Processed forensic databases (AXIOM, PA, etc.)
#[cfg(feature = "flavor-review")]
pub mod project_comparison; // Project comparison and merge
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

mod adapters;
pub use adapters::artifacts as artifact_readers;
pub use adapters::{ad1, archive, containers, ewf, formats, l01_writer, raw, ufed};
mod infrastructure;
pub use infrastructure::{app_paths, common, logging};

mod services;
mod storage;
#[cfg(feature = "flavor-review")]
pub use storage::project_recovery;
pub use storage::{database, project_db};

mod app;
pub use app::{menu, run_acquire};

/// Main entry point — dispatches to the correct build flavor at compile time.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();

    #[cfg(feature = "flavor-review")]
    app::run_full(context);

    #[cfg(not(feature = "flavor-review"))]
    run_acquire(context);
}
