// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details

//! Windows EVTX metadata from the same read-only byte source as the parent artifact.
//! Malformed streams never contribute a successful count or sample.

pub(super) mod decode;

use super::{artifact_extension_matches, truncate_metadata_value};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{read_range_fully, NormalizedArtifact};

pub(super) async fn enrich_evtx_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    if !artifact_extension_matches(artifact, &["evtx", "evt"]) {
        return Ok(());
    }
    let metadata = &mut artifact.metadata;
    metadata.retain(|key, _| !key.starts_with("evtx."));
    if artifact
        .extension
        .as_deref()
        .is_some_and(|e| e.eq_ignore_ascii_case("evt"))
    {
        metadata.insert("evtx.status".into(), "unsupported".into());
        metadata.insert("evtx.reason".into(), "Legacy EVT format".into());
        return Ok(());
    }
    let source = source.clone();
    let expected = artifact.source_ref.clone();
    let size = artifact.size;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let bytes = open_hash_source(&source)?;
        if bytes.source_ref() != expected || bytes.len().map_err(|e| e.to_string())? != size {
            return Err("Event log identity or size changed".to_string());
        }
        decode::scan(
            size,
            |offset, len| read_range_fully(bytes.as_ref(), offset, len).map_err(|e| e.to_string()),
            |_| {},
        )
    })
    .await
    .map_err(|_| "EVTX reader task failed".to_string())
    .and_then(|r| r);
    match result {
        Ok(fields) => metadata.extend(fields),
        Err(reason) => {
            metadata.insert("evtx.status".into(), "unavailable".into());
            metadata.insert("evtx.reason".into(), truncate_metadata_value(&reason, 180));
        }
    }
    Ok(())
}
