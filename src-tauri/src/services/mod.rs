// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Blocking operations can run without a webview. Commands own the
//! async boundary, window targeting, and event names.

pub(crate) mod acquisition;
pub(crate) mod export;
pub(crate) mod hashing;

#[cfg(test)]
mod tests;
