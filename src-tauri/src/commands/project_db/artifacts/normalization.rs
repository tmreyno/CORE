// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::MAX_ARTIFACT_METADATA_VALUE_CHARS;
use crate::common::NormalizedArtifact;
use crate::project_db::DbNormalizedArtifact;
use std::collections::BTreeMap;

pub(super) const ARTIFACT_TRUNCATED_SUFFIX: &str = "... [truncated]";
pub(super) const MAX_ARTIFACT_METADATA_ENTRIES: usize = 96;
pub(super) const MAX_ARTIFACT_JSON_ITEMS: usize = 256;
const MAX_ARTIFACT_JSON_DEPTH: usize = 4;
pub(super) const MAX_ARTIFACT_JSON_CHARS: usize = 65_536;
pub(super) const MAX_ARTIFACT_PREVIEW_CHARS: usize = 16_384;
pub(super) const MAX_ARTIFACT_FIELD_CHARS: usize = 4096;
pub(super) const MAX_ARTIFACT_EXTRACTOR_CHARS: usize = 128;
pub(super) const DEFAULT_ARTIFACT_EXTRACTOR: &str = "core-artifact-extractor";

pub(super) fn normalized_to_db_artifact(
    artifact: &NormalizedArtifact,
    evidence_file_id: Option<String>,
    extractor: String,
) -> Result<DbNormalizedArtifact, String> {
    let extractor = normalize_artifact_extractor(Some(extractor));
    let source_ref_json = serde_json::to_string(&artifact.source_ref)
        .map_err(|e| format!("Failed to serialize artifact source ref: {e}"))?;
    // A shortened identity is not a valid locator. Keep previews bounded,
    // but reject provenance which cannot be represented losslessly.
    if artifact.source_id != artifact.source_ref.display_id()
        || [&artifact.id, &artifact.source_id]
            .into_iter()
            .chain(evidence_file_id.iter())
            .any(|v| v.trim().is_empty() || v.chars().count() > MAX_ARTIFACT_FIELD_CHARS)
        || source_ref_json.chars().count() > MAX_ARTIFACT_JSON_CHARS
    {
        return Err("Invalid or oversized artifact provenance".into());
    }
    let metadata = bounded_artifact_metadata(&artifact.metadata);
    let metadata_json = serde_json::to_string(&metadata)
        .map_err(|e| format!("Failed to serialize artifact metadata: {e}"))?;

    let record = DbNormalizedArtifact {
        id: artifact.id.clone(),
        evidence_file_id,
        source_id: artifact.source_id.clone(),
        source_ref_json,
        name: truncate_chars_with_suffix(&artifact.name, MAX_ARTIFACT_FIELD_CHARS),
        extension: artifact
            .extension
            .as_ref()
            .map(|value| truncate_chars_with_suffix(value, MAX_ARTIFACT_FIELD_CHARS)),
        size: artifact_size_to_i64(artifact.size)?,
        mime_type: artifact
            .mime_type
            .as_ref()
            .map(|value| truncate_chars_with_suffix(value, MAX_ARTIFACT_FIELD_CHARS)),
        type_description: truncate_chars_with_suffix(
            &artifact.type_description,
            MAX_ARTIFACT_FIELD_CHARS,
        ),
        category: truncate_chars_with_suffix(&artifact.category, MAX_ARTIFACT_FIELD_CHARS),
        confidence: truncate_chars_with_suffix(&artifact.confidence, MAX_ARTIFACT_FIELD_CHARS),
        is_text: artifact.is_text,
        content_preview: artifact
            .content_preview
            .as_ref()
            .map(|value| truncate_chars_with_suffix(value, MAX_ARTIFACT_PREVIEW_CHARS)),
        metadata_json: Some(bounded_artifact_json_text(
            &metadata_json,
            MAX_ARTIFACT_JSON_CHARS,
        )),
        extracted_at: chrono::Utc::now().to_rfc3339(),
        extractor,
    };

    Ok(record)
}

fn artifact_size_to_i64(size: u64) -> Result<i64, String> {
    i64::try_from(size).map_err(|_| format!("Artifact size exceeds project DB range: {size} bytes"))
}

pub(super) fn normalize_artifact_extractor(extractor: Option<String>) -> String {
    let value = extractor
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_ARTIFACT_EXTRACTOR);

    truncate_chars(value, MAX_ARTIFACT_EXTRACTOR_CHARS)
}

pub(super) fn bounded_artifact_record_for_response(
    mut artifact: DbNormalizedArtifact,
) -> DbNormalizedArtifact {
    artifact.id = truncate_chars_with_suffix(&artifact.id, MAX_ARTIFACT_FIELD_CHARS);
    artifact.evidence_file_id = artifact
        .evidence_file_id
        .map(|value| truncate_chars_with_suffix(&value, MAX_ARTIFACT_FIELD_CHARS));
    artifact.source_id = truncate_chars_with_suffix(&artifact.source_id, MAX_ARTIFACT_FIELD_CHARS);
    if artifact.source_ref_json.chars().count() > MAX_ARTIFACT_JSON_CHARS {
        artifact.source_ref_json = r#"{"truncated":true}"#.into();
    }
    artifact.name = truncate_chars_with_suffix(&artifact.name, MAX_ARTIFACT_FIELD_CHARS);
    artifact.extension = artifact
        .extension
        .map(|value| truncate_chars_with_suffix(&value, MAX_ARTIFACT_FIELD_CHARS));
    artifact.mime_type = artifact
        .mime_type
        .map(|value| truncate_chars_with_suffix(&value, MAX_ARTIFACT_FIELD_CHARS));
    artifact.type_description =
        truncate_chars_with_suffix(&artifact.type_description, MAX_ARTIFACT_FIELD_CHARS);
    artifact.category = truncate_chars_with_suffix(&artifact.category, MAX_ARTIFACT_FIELD_CHARS);
    artifact.confidence =
        truncate_chars_with_suffix(&artifact.confidence, MAX_ARTIFACT_FIELD_CHARS);
    artifact.content_preview = artifact
        .content_preview
        .map(|value| truncate_chars_with_suffix(&value, MAX_ARTIFACT_PREVIEW_CHARS));
    artifact.metadata_json = artifact
        .metadata_json
        .map(|value| bounded_artifact_json_text(&value, MAX_ARTIFACT_JSON_CHARS));
    artifact.extracted_at =
        truncate_chars_with_suffix(&artifact.extracted_at, MAX_ARTIFACT_FIELD_CHARS);
    artifact.extractor = truncate_chars_with_suffix(&artifact.extractor, MAX_ARTIFACT_FIELD_CHARS);
    artifact
}

fn bounded_artifact_metadata(metadata: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    metadata
        .iter()
        .take(MAX_ARTIFACT_METADATA_ENTRIES)
        .map(|(key, value)| {
            (
                truncate_chars_with_suffix(key, MAX_ARTIFACT_FIELD_CHARS),
                truncate_chars_with_suffix(value, MAX_ARTIFACT_METADATA_VALUE_CHARS),
            )
        })
        .collect()
}

fn truncate_chars_with_suffix(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let suffix_chars = ARTIFACT_TRUNCATED_SUFFIX.chars().count();
    let keep_chars = max_chars.saturating_sub(suffix_chars);
    let end = value
        .char_indices()
        .nth(keep_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    let mut truncated = String::with_capacity(end + ARTIFACT_TRUNCATED_SUFFIX.len());
    truncated.push_str(&value[..end]);
    truncated.push_str(ARTIFACT_TRUNCATED_SUFFIX);
    truncated
}

pub(super) fn bounded_artifact_json_text(value: &str, max_chars: usize) -> String {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(value) else {
        return if value.chars().count() <= max_chars {
            value.to_string()
        } else {
            truncate_chars_with_suffix(value, max_chars)
        };
    };
    let bounded = bounded_artifact_json_value(json, 0);
    let Ok(serialized) = serde_json::to_string(&bounded) else {
        return "{\"truncated\":true}".to_string();
    };

    if serialized.chars().count() <= max_chars {
        serialized
    } else {
        "{\"truncated\":true}".to_string()
    }
}

fn bounded_artifact_json_value(value: serde_json::Value, depth: usize) -> serde_json::Value {
    if depth >= MAX_ARTIFACT_JSON_DEPTH {
        return serde_json::Value::String(ARTIFACT_TRUNCATED_SUFFIX.to_string());
    }

    match value {
        serde_json::Value::String(value) => {
            serde_json::Value::String(truncate_chars_with_suffix(&value, MAX_ARTIFACT_FIELD_CHARS))
        }
        serde_json::Value::Array(values) => serde_json::Value::Array(
            values
                .into_iter()
                .take(MAX_ARTIFACT_JSON_ITEMS)
                .map(|value| bounded_artifact_json_value(value, depth + 1))
                .collect(),
        ),
        serde_json::Value::Object(object) => {
            let mut bounded = serde_json::Map::new();
            for (key, value) in object.into_iter().take(MAX_ARTIFACT_JSON_ITEMS) {
                bounded.insert(
                    truncate_chars_with_suffix(&key, MAX_ARTIFACT_FIELD_CHARS),
                    bounded_artifact_json_value(value, depth + 1),
                );
            }
            serde_json::Value::Object(bounded)
        }
        value @ (serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)) => value,
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let end = value
        .char_indices()
        .nth(max_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    value[..end].to_string()
}
