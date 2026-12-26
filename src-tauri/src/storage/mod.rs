// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Persistent global state, project files and window-scoped SQLite sessions.

pub mod database;
pub mod project_db;
pub(crate) mod project_file;
#[cfg(feature = "flavor-review")]
pub mod project_recovery;
pub(crate) mod sessions;
