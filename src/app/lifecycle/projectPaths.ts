// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

export const isCffxProjectPath = (path: string) => path.toLowerCase().endsWith(".cffx");
export const isAcquisitionSessionPath = (path: string) => path.toLowerCase().endsWith(".acquisition.json");
