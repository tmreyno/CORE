// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// Compare absolute instants across offsets. Preserve the source strings in
// exported records. Summaries use UTC so equal instants share a bin.
pub(crate) fn utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.to_utc())
}

pub(crate) fn activity_key(s: &str) -> (bool, Option<chrono::DateTime<chrono::Utc>>) {
    let time = utc(s);
    (time.is_none(), time)
}
