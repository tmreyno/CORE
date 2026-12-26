// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri Commands Module
//!
//! This module organizes all Tauri commands into logical groups for better
//! maintainability. Each submodule contains related commands.
//!
//! ## Command Groups
//!
//! - `container`: AD1 container operations (V1 and V2)
//! - `lazy_loading`: Unified lazy loading for all container types
//! - `archive`: Archive tree listing and extraction (ZIP, 7z, RAR, TAR)
//! - `archive_create`: Archive creation using sevenzip-ffi (7z format)
//! - `ufed`: UFED container operations
//! - `ewf`: EWF/E01 format operations
//! - `raw`: Raw disk image operations
//! - `vfs`: Virtual filesystem for disk image mounting
//! - `hash`: Batch hashing operations
//! - `system`: System stats and monitoring
//! - `analysis`: Data viewing, hex dump, entropy analysis
//! - `database`: SQLite persistence operations
//! - `project`: Project file handling
//! - `viewer`: File viewer operations
//! - `discovery`: Path and evidence discovery utilities
//! - `export`: File export operations

pub mod acquisition_manifest;
pub mod analysis;
pub mod archive; // Archive inspection only (no creation)
pub mod archive_create; // Archive creation with sevenzip-ffi
pub mod artifacts; // Normalized artifact extraction
pub mod companion; // Acquisition companion file writer/reader
pub mod container;
pub mod database;
pub mod device; // Raw device access, privilege detection, physical disk ops
pub mod discovery;
pub mod ewf;
pub mod ewf_export; // EWF/E01 export (write) commands using libewf-ffi
#[cfg(test)]
mod interruption_tests;
mod physical_media;
mod post_acquisition;

pub mod aff4_export; // AFF4 forensic container export (pure-Rust writer)
mod ewf_export_types;
mod ewf_helpers;
pub mod ewf_read; // EWF image info reader (libewf-ffi)
pub mod export;
pub mod hash;
pub(crate) mod hash_queue;
pub mod l01_export; // L01 logical evidence export (pure-Rust writer)
pub mod lazy_loading;
pub mod memory_capture; // Live RAM capture (Linux /proc/kcore, Windows WinPmem)
pub mod portable; // Portable mode detection and path management
pub mod project;
pub mod project_db; // Per-project .ffxdb database commands
pub mod raw;
pub mod raw_export; // Raw disk image (.dd/.img) export
pub mod segment_inventory;
pub mod segment_verify; // Post-acquisition segment hashing
pub mod system;
pub mod triage; // Forensic triage collection + credential scanning
pub mod ufed;
pub mod vfs;

// Review-only command modules (viewers, reports, search, analysis tools)
#[cfg(feature = "flavor-review")]
pub mod dedup;
#[cfg(feature = "flavor-review")]
pub mod project_advanced;
#[cfg(feature = "flavor-review")]
pub mod project_extended;
#[cfg(feature = "flavor-review")]
pub mod project_merge;
#[cfg(feature = "flavor-review")]
pub mod search;
#[cfg(feature = "flavor-review")]
pub mod viewer;

// =============================================================================
// Shared Types (used across multiple command modules)
// =============================================================================

/// Progress event for verification operations
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyProgress {
    pub path: String,
    pub current: u64,
    pub total: u64,
    pub percent: f64,
}

// Re-export all commands for easy registration in lib.rs
pub use aff4_export::*;
pub use analysis::*;
pub use archive::*; // Archive inspection commands only
pub use archive_create::*; // Archive creation commands
pub use artifacts::*;
pub use container::*;
pub use database::*;
pub use discovery::*;
pub use ewf::*;
pub use ewf_export::*;
pub use ewf_read::*;
pub use export::*;
pub use hash::*;
pub use l01_export::*;
pub use lazy_loading::*;
pub use project::*;
pub use project_db::*;
pub use raw::*;
pub use raw_export::*;
pub use segment_inventory::*;
pub use segment_verify::*;
pub use system::*;
pub use vfs::*;

// Review-only re-exports
#[cfg(feature = "flavor-review")]
pub use dedup::*;
#[cfg(feature = "flavor-review")]
pub use project_advanced::*;
#[cfg(feature = "flavor-review")]
pub use project_extended::*;
#[cfg(feature = "flavor-review")]
pub use project_merge::*;
#[cfg(feature = "flavor-review")]
pub use search::*;
#[cfg(feature = "flavor-review")]
pub use viewer::*;
