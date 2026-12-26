// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for normalized artifact persistence.

mod binary;
mod evtx;
mod identity;
mod images;
mod linux;
mod macos;
mod normalization;
mod persistence;
#[cfg(test)]
mod provenance_tests;
mod registry;
mod source_cache;
mod sqlite;
#[cfg(test)]
mod tests;
#[cfg(feature = "mod-viewers")]
pub mod timeline;
mod unix_accounts;
mod windows;

use super::{with_project_db, ProjectOwner};
use crate::commands::artifacts::artifact_extract_source;
use crate::commands::hash::HashSourceInput;
use crate::common::{ArtifactExtractionOptions, NormalizedArtifact};
use crate::project_db::{
    DbArtifactCategorySummary, DbArtifactEvidenceSummary, DbArtifactExtractorSummary,
    DbEvidenceFile, DbNormalizedArtifact,
};
use binary::{enrich_binary_artifact_metadata, is_binary_driver_artifact_source};
use identity::{
    enrich_system_identity_artifact_metadata, is_system_identity_source, source_input_identity_path,
};
use images::enrich_image_artifact_metadata;
use normalization::{
    bounded_artifact_record_for_response, normalize_artifact_extractor, normalized_to_db_artifact,
};
use sqlite::enrich_sqlite_artifact_metadata;
use std::collections::BTreeMap;
const MAX_SYSTEM_IDENTITY_LIST_ITEMS: usize = 32;
const MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS: usize = 160;
const UNIX_REGULAR_USER_MAX_UID: u32 = 60000;
const MAX_ARTIFACT_RESPONSE_ROWS: usize = 10_000;
const MAX_ARTIFACT_METADATA_VALUE_CHARS: usize = 384;
const MAX_SYSTEM_IDENTITY_COLLECTION_SOURCES: usize = 512;
const MAX_BINARY_ARTIFACT_COLLECTION_SOURCES: usize = 256;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbExtractArtifactRequest {
    pub source: HashSourceInput,
    pub options: Option<ArtifactExtractionOptions>,
    pub evidence_file_id: Option<String>,
    pub evidence_file: Option<DbEvidenceFile>,
    pub extractor: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbExtractArtifactResult {
    pub artifact: NormalizedArtifact,
    pub record: DbNormalizedArtifact,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbCollectSystemIdentityRequest {
    pub sources: Vec<HashSourceInput>,
    pub options: Option<ArtifactExtractionOptions>,
    pub evidence_file_id: Option<String>,
    pub evidence_file: Option<DbEvidenceFile>,
    pub extractor: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbSystemIdentityCollectionError {
    pub source_id: String,
    pub error: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbCollectSystemIdentityResult {
    pub scanned: usize,
    pub matched: usize,
    pub inserted: usize,
    pub skipped: usize,
    pub records: Vec<DbNormalizedArtifact>,
    pub errors: Vec<ProjectDbSystemIdentityCollectionError>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbCollectBinaryArtifactsRequest {
    pub sources: Vec<HashSourceInput>,
    pub options: Option<ArtifactExtractionOptions>,
    pub evidence_file_id: Option<String>,
    pub evidence_file: Option<DbEvidenceFile>,
    pub extractor: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbBinaryArtifactCollectionError {
    pub source_id: String,
    pub error: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDbCollectBinaryArtifactsResult {
    pub scanned: usize,
    pub matched: usize,
    pub inserted: usize,
    pub skipped: usize,
    pub records: Vec<DbNormalizedArtifact>,
    pub errors: Vec<ProjectDbBinaryArtifactCollectionError>,
}

/// Insert or replace a normalized artifact record.
#[tauri::command]
pub fn project_db_upsert_artifact(
    window: tauri::Window,
    artifact: DbNormalizedArtifact,
) -> Result<(), String> {
    with_project_db(window.label(), |db| {
        persistence::persist_records(db, None, std::slice::from_ref(&artifact))
    })
}

/// Get a normalized artifact by ID.
#[tauri::command]
pub fn project_db_get_artifact(
    window: tauri::Window,
    id: String,
) -> Result<Option<DbNormalizedArtifact>, String> {
    with_project_db(window.label(), |db| db.get_artifact(&id))
        .map(|artifact| artifact.map(bounded_artifact_record_for_response))
}

/// List normalized artifacts across the active project.
#[tauri::command]
pub fn project_db_list_artifacts(
    window: tauri::Window,
    limit: Option<i64>,
) -> Result<Vec<DbNormalizedArtifact>, String> {
    with_project_db(window.label(), |db| db.list_artifacts(limit)).map(|artifacts| {
        artifacts
            .into_iter()
            .take(MAX_ARTIFACT_RESPONSE_ROWS)
            .map(bounded_artifact_record_for_response)
            .collect()
    })
}

/// List normalized artifacts for an evidence file.
#[tauri::command]
pub fn project_db_list_artifacts_for_evidence(
    window: tauri::Window,
    evidence_file_id: String,
) -> Result<Vec<DbNormalizedArtifact>, String> {
    with_project_db(window.label(), |db| {
        db.list_artifacts_for_evidence(&evidence_file_id)
    })
    .map(|artifacts| {
        artifacts
            .into_iter()
            .take(MAX_ARTIFACT_RESPONSE_ROWS)
            .map(bounded_artifact_record_for_response)
            .collect()
    })
}

/// List normalized artifacts by category.
#[tauri::command]
pub fn project_db_list_artifacts_by_category(
    window: tauri::Window,
    category: String,
    limit: Option<i64>,
) -> Result<Vec<DbNormalizedArtifact>, String> {
    with_project_db(window.label(), |db| {
        db.list_artifacts_by_category(&category, limit)
    })
    .map(|artifacts| {
        artifacts
            .into_iter()
            .take(MAX_ARTIFACT_RESPONSE_ROWS)
            .map(bounded_artifact_record_for_response)
            .collect()
    })
}

/// Summarize normalized artifacts by category.
#[tauri::command]
pub fn project_db_summarize_artifacts_by_category(
    window: tauri::Window,
) -> Result<Vec<DbArtifactCategorySummary>, String> {
    with_project_db(window.label(), |db| db.summarize_artifacts_by_category())
}

/// Summarize normalized artifacts by evidence file.
#[tauri::command]
pub fn project_db_summarize_artifacts_by_evidence(
    window: tauri::Window,
) -> Result<Vec<DbArtifactEvidenceSummary>, String> {
    with_project_db(window.label(), |db| db.summarize_artifacts_by_evidence())
}

/// Summarize normalized artifacts by extractor engine.
#[tauri::command]
pub fn project_db_summarize_artifacts_by_extractor(
    window: tauri::Window,
) -> Result<Vec<DbArtifactExtractorSummary>, String> {
    with_project_db(window.label(), |db| db.summarize_artifacts_by_extractor())
}

/// Extract a normalized artifact from a source and persist it to the active
/// project database.
#[tauri::command]
pub async fn project_db_extract_artifact_source(
    window: tauri::Window,
    request: ProjectDbExtractArtifactRequest,
) -> Result<ProjectDbExtractArtifactResult, String> {
    let ProjectDbExtractArtifactRequest {
        source,
        options,
        evidence_file_id,
        evidence_file,
        extractor,
    } = request;

    let owner = ProjectOwner::capture(window.label())?;
    let resolved_evidence_id = resolve_evidence_id(evidence_file.as_ref(), evidence_file_id)?;
    let (artifact, record) = extract_project_db_artifact_record(
        source,
        options,
        resolved_evidence_id,
        normalize_artifact_extractor(extractor),
    )
    .await?;
    persistence::save(
        &owner,
        evidence_file.as_ref(),
        std::slice::from_ref(&record),
    )?;

    Ok(ProjectDbExtractArtifactResult { artifact, record })
}

/// Extract and persist known OS identity artifacts from a batch of candidate
/// evidence sources. This is intended for evidence-tree collection workflows:
/// callers may provide mixed files, and the backend keeps only recognized
/// Windows, Linux, and macOS identity paths.
#[tauri::command]
pub async fn project_db_collect_system_identity_sources(
    window: tauri::Window,
    request: ProjectDbCollectSystemIdentityRequest,
) -> Result<ProjectDbCollectSystemIdentityResult, String> {
    let ProjectDbCollectSystemIdentityRequest {
        sources,
        options,
        evidence_file_id,
        evidence_file,
        extractor,
    } = request;

    if sources.len() > MAX_SYSTEM_IDENTITY_COLLECTION_SOURCES {
        return Err(format!(
            "System identity collection source count exceeds limit: {} > {}",
            sources.len(),
            MAX_SYSTEM_IDENTITY_COLLECTION_SOURCES
        ));
    }

    let scanned = sources.len();
    let owner = ProjectOwner::capture(window.label())?;
    let resolved_evidence_id = resolve_evidence_id(evidence_file.as_ref(), evidence_file_id)?;
    let extractor = extractor
        .map(|value| normalize_artifact_extractor(Some(value)))
        .filter(|value| value != "artifact_extract_source")
        .unwrap_or_else(|| "system_identity_collector".to_string());

    let mut matched = 0usize;
    let mut records = Vec::new();
    let mut errors = Vec::new();

    for source in sources {
        let source_id = source_input_identity_path(&source);
        if !is_system_identity_source(&source_id) {
            continue;
        }
        matched += 1;

        match extract_project_db_artifact_record(
            source,
            options.clone(),
            resolved_evidence_id.clone(),
            extractor.clone(),
        )
        .await
        {
            Ok((_artifact, record)) => records.push(record),
            Err(error) => errors.push(ProjectDbSystemIdentityCollectionError {
                source_id,
                error: truncate_metadata_value(&error, 180),
            }),
        }
    }

    let inserted = records.len();
    let skipped = scanned.saturating_sub(matched);

    persistence::save(&owner, evidence_file.as_ref(), &records)?;

    Ok(ProjectDbCollectSystemIdentityResult {
        scanned,
        matched,
        inserted,
        skipped,
        records,
        errors,
    })
}

/// Extract and persist driver/module binary artifacts from a batch of candidate
/// evidence sources. This intentionally filters to driver-like paths so loading
/// a folder does not trigger broad executable analysis across an image.
#[tauri::command]
pub async fn project_db_collect_binary_artifact_sources(
    window: tauri::Window,
    request: ProjectDbCollectBinaryArtifactsRequest,
) -> Result<ProjectDbCollectBinaryArtifactsResult, String> {
    let ProjectDbCollectBinaryArtifactsRequest {
        sources,
        options,
        evidence_file_id,
        evidence_file,
        extractor,
    } = request;

    if sources.len() > MAX_BINARY_ARTIFACT_COLLECTION_SOURCES {
        return Err(format!(
            "Binary artifact collection source count exceeds limit: {} > {}",
            sources.len(),
            MAX_BINARY_ARTIFACT_COLLECTION_SOURCES
        ));
    }

    let scanned = sources.len();
    let owner = ProjectOwner::capture(window.label())?;
    let resolved_evidence_id = resolve_evidence_id(evidence_file.as_ref(), evidence_file_id)?;
    let extractor = extractor
        .map(|value| normalize_artifact_extractor(Some(value)))
        .filter(|value| value != "artifact_extract_source")
        .unwrap_or_else(|| "binary_artifact_collector".to_string());

    let mut matched = 0usize;
    let mut records = Vec::new();
    let mut errors = Vec::new();

    for source in sources {
        let source_id = source_input_identity_path(&source);
        if !is_binary_driver_artifact_source(&source_id) {
            continue;
        }
        matched += 1;

        match extract_project_db_artifact_record(
            source,
            options.clone(),
            resolved_evidence_id.clone(),
            extractor.clone(),
        )
        .await
        {
            Ok((_artifact, record)) => records.push(record),
            Err(error) => errors.push(ProjectDbBinaryArtifactCollectionError {
                source_id,
                error: truncate_metadata_value(&error, 180),
            }),
        }
    }

    let inserted = records.len();
    let skipped = scanned.saturating_sub(matched);

    persistence::save(&owner, evidence_file.as_ref(), &records)?;

    Ok(ProjectDbCollectBinaryArtifactsResult {
        scanned,
        matched,
        inserted,
        skipped,
        records,
        errors,
    })
}

fn resolve_evidence_id(
    file: Option<&DbEvidenceFile>,
    id: Option<String>,
) -> Result<Option<String>, String> {
    if let (Some(file), Some(id)) = (file, &id) {
        if &file.id != id {
            return Err("Conflicting evidence identifiers for artifact extraction".into());
        }
    }
    Ok(file.map(|f| f.id.clone()).or(id))
}

async fn extract_project_db_artifact_record(
    source: HashSourceInput,
    options: Option<ArtifactExtractionOptions>,
    evidence_file_id: Option<String>,
    extractor: String,
) -> Result<(NormalizedArtifact, DbNormalizedArtifact), String> {
    let source_for_enrichment = source.clone();
    let mut artifact = artifact_extract_source(source, options).await?;
    if source_for_enrichment
        .size
        .is_some_and(|size| size != artifact.size)
    {
        return Err("Artifact source size changed before extraction".into());
    }
    enrich_sqlite_artifact_metadata(&source_for_enrichment, &mut artifact).await?;
    evtx::enrich_evtx_artifact_metadata(&source_for_enrichment, &mut artifact).await?;
    enrich_image_artifact_metadata(&source_for_enrichment, &mut artifact).await?;
    enrich_binary_artifact_metadata(&source_for_enrichment, &mut artifact).await?;
    enrich_system_identity_artifact_metadata(&source_for_enrichment, &mut artifact).await?;
    let record = normalized_to_db_artifact(&artifact, evidence_file_id, extractor)?;
    Ok((artifact, record))
}

fn insert_joined_metadata(metadata: &mut BTreeMap<String, String>, key: &str, values: &[String]) {
    if values.is_empty() {
        return;
    }
    metadata.insert(
        key.to_string(),
        truncate_metadata_value(&values.join("; "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
    );
}

fn parse_key_value_lines(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            let value = value.trim().trim_matches('"').trim_matches('\'').trim();
            if key.trim().is_empty() || value.is_empty() {
                return None;
            }
            Some((
                key.trim().to_string(),
                truncate_metadata_value(value, MAX_ARTIFACT_METADATA_VALUE_CHARS),
            ))
        })
        .collect()
}

fn push_unique_limited(values: &mut Vec<String>, value: String) {
    if values.len() >= MAX_SYSTEM_IDENTITY_LIST_ITEMS || values.contains(&value) {
        return;
    }
    values.push(value);
}

fn insert_trimmed_metadata(metadata: &mut BTreeMap<String, String>, key: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    metadata.insert(key.to_string(), truncate_metadata_value(value, 180));
}

fn insert_optional_metadata(
    metadata: &mut BTreeMap<String, String>,
    key: &str,
    value: Option<&str>,
) {
    if let Some(value) = value {
        insert_trimmed_metadata(metadata, key, value);
    }
}

fn artifact_extension_matches(artifact: &NormalizedArtifact, extensions: &[&str]) -> bool {
    let Some(extension) = artifact.extension.as_deref() else {
        return false;
    };
    extensions
        .iter()
        .any(|candidate| extension.eq_ignore_ascii_case(candidate))
}

fn truncate_metadata_value(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let mut truncated: String = value.chars().take(max_chars).collect();
    truncated.push_str("...");
    truncated
}
