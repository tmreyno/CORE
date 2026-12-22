// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::with_project_db;
use crate::project_db::{DbEvidenceFile, DbNormalizedArtifact};

pub(super) fn save(
    window_label: &str,
    evidence_file: Option<&DbEvidenceFile>,
    records: &[DbNormalizedArtifact],
) -> Result<(), String> {
    with_project_db(window_label, |db| {
        persist_records(db, evidence_file, records)
    })
}

pub(super) fn persist_records(
    db: &crate::project_db::ProjectDatabase,
    evidence_file: Option<&DbEvidenceFile>,
    records: &[DbNormalizedArtifact],
) -> rusqlite::Result<()> {
    if let Some(file) = evidence_file {
        db.upsert_evidence_file(file)?;
    }
    for record in records {
        db.upsert_artifact(record)?;
    }
    Ok(())
}
