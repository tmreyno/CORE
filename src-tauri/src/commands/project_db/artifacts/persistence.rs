// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::ProjectOwner;
use crate::project_db::{DbEvidenceFile, DbNormalizedArtifact};

pub(super) fn save(
    owner: &ProjectOwner,
    evidence_file: Option<&DbEvidenceFile>,
    records: &[DbNormalizedArtifact],
) -> Result<(), String> {
    owner.with(|db| persist_records(db, evidence_file, records))
}

pub(super) fn persist_records(
    db: &crate::project_db::ProjectDatabase,
    evidence_file: Option<&DbEvidenceFile>,
    records: &[DbNormalizedArtifact],
) -> rusqlite::Result<()> {
    db.save_artifact_collection(evidence_file, records)
}
