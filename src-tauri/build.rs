// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

#[path = "src/search/ocr/build.rs"]
mod ocr_bridge;

fn main() {
    ocr_bridge::build();
    tauri_build::build()
}
