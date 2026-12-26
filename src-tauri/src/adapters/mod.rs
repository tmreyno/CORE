// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Desktop integration for the forensic format crates.

pub mod ad1; // AccessData Logical Image (FTK)
pub mod archive; // Archive formats (7z, ZIP, RAR, etc.) - READ ONLY
pub mod artifacts; // Shared readers for project extraction and document previews
pub mod containers; // Container abstraction layer
pub mod ewf; // Expert Witness Format (E01/L01/Ex01/Lx01) parser
pub mod formats; // Centralized format definitions and detection
pub mod l01_writer; // Pure-Rust L01 logical evidence file writer
pub mod raw; // Raw disk images (.dd, .raw, .img, .001, etc.)
pub mod ufed; // UFED containers (UFD, UFDR, UFDX)
