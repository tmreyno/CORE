// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::source_cache::{
    artifact_source_cache_get, artifact_source_cache_insert, artifact_source_cache_key,
    copy_artifact_source,
};
use super::{artifact_extension_matches, truncate_metadata_value};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{EvidenceByteSource, EvidenceSourceRef, NormalizedArtifact};
use crate::viewer::document::database_viewer::get_database_info;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

static SQLITE_ARTIFACT_SOURCE_CACHE: LazyLock<Mutex<HashMap<String, PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
const SQLITE_METADATA_NAME_LIMIT: usize = 12;
const SQLITE_ARTIFACT_SOURCE_CACHE_MAX_ENTRIES: usize = 16;
const SQLITE_ARTIFACT_SOURCE_MAX_BYTES: u64 = 512 * 1024 * 1024;

pub(super) async fn enrich_sqlite_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    if !is_sqlite_artifact(artifact) {
        return Ok(());
    }

    let source = source.clone();
    let metadata_result =
        tauri::async_runtime::spawn_blocking(move || sqlite_artifact_metadata_from_source(&source))
            .await
            .map_err(|e| format!("SQLite artifact metadata task failed: {e}"))?;

    match metadata_result {
        Ok(metadata) => {
            artifact.metadata.extend(metadata);
        }
        Err(error) => {
            artifact
                .metadata
                .insert("sqlite.schemaStatus".to_string(), "unavailable".to_string());
            artifact.metadata.insert(
                "sqlite.schemaError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    Ok(())
}

pub(super) fn is_sqlite_artifact(artifact: &NormalizedArtifact) -> bool {
    artifact.category == "database"
        || artifact.mime_type.as_deref() == Some("application/x-sqlite3")
        || artifact_extension_matches(artifact, &["db", "sqlite", "sqlite3", "sqlitedb"])
}

pub(super) fn sqlite_artifact_metadata_from_source(
    source: &HashSourceInput,
) -> Result<BTreeMap<String, String>, String> {
    with_sqlite_artifact_source(source, |path, _source_id| {
        let info = get_database_info(path).map_err(|e| e.to_string())?;
        let mut metadata = BTreeMap::new();

        let user_tables: Vec<_> = info
            .tables
            .iter()
            .filter(|table| !table.is_system)
            .collect();
        let system_tables: Vec<_> = info.tables.iter().filter(|table| table.is_system).collect();
        let total_rows = sqlite_total_rows(&info.tables);

        metadata.insert(
            "sqlite.tableCount".to_string(),
            info.tables.len().to_string(),
        );
        metadata.insert("sqlite.viewCount".to_string(), info.views.len().to_string());
        metadata.insert(
            "sqlite.userTableCount".to_string(),
            user_tables.len().to_string(),
        );
        metadata.insert(
            "sqlite.systemTableCount".to_string(),
            system_tables.len().to_string(),
        );
        metadata.insert("sqlite.totalRows".to_string(), total_rows.to_string());
        metadata.insert("sqlite.journalMode".to_string(), info.journal_mode);
        metadata.insert("sqlite.sqliteVersion".to_string(), info.sqlite_version);

        if !info.tables.is_empty() {
            metadata.insert(
                "sqlite.tableNames".to_string(),
                limited_names(info.tables.iter().map(|table| table.name.as_str())),
            );
            metadata.insert("sqlite.tables".to_string(), table_summaries(&info.tables));
        }
        if !info.views.is_empty() {
            metadata.insert(
                "sqlite.viewNames".to_string(),
                limited_names(info.views.iter().map(String::as_str)),
            );
        }
        if let Some(largest) = info.tables.iter().max_by_key(|table| table.row_count) {
            metadata.insert(
                "sqlite.largestTable".to_string(),
                format!("{} ({} rows)", largest.name, largest.row_count),
            );
        }

        Ok(metadata)
    })
}

fn with_sqlite_artifact_source<T>(
    source: &HashSourceInput,
    operation: impl FnOnce(&Path, String) -> Result<T, String>,
) -> Result<T, String> {
    let byte_source = open_hash_source(source)?;
    let source_ref = byte_source.source_ref();
    let source_id = source_ref.display_id();
    let size = byte_source.len().map_err(|e| e.to_string())?;
    if size > SQLITE_ARTIFACT_SOURCE_MAX_BYTES {
        return Err(format!(
            "SQLite artifact source is too large for schema extraction: {size} bytes > {SQLITE_ARTIFACT_SOURCE_MAX_BYTES} bytes"
        ));
    }

    if let EvidenceSourceRef::LocalFile { path } = &source_ref {
        return operation(Path::new(path), source_id);
    }

    let cache_path =
        cached_sqlite_artifact_source_path(byte_source.as_ref(), &source_ref, size, &source_id)?;
    operation(&cache_path, source_id)
}

pub(super) fn cached_sqlite_artifact_source_path(
    byte_source: &dyn EvidenceByteSource,
    source_ref: &EvidenceSourceRef,
    size: u64,
    source_id: &str,
) -> Result<PathBuf, String> {
    let cache_key = artifact_source_cache_key(source_ref, size);
    if let Some(path) = artifact_source_cache_get(&SQLITE_ARTIFACT_SOURCE_CACHE, &cache_key) {
        return Ok(path);
    }

    let cache_dir = std::env::temp_dir().join("core-ffx-artifact-db-cache");
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed to create SQLite artifact cache directory: {e}"))?;
    let cache_path = cache_dir.join(format!("{cache_key}.sqlite"));

    if cache_path.exists() {
        artifact_source_cache_insert(
            &SQLITE_ARTIFACT_SOURCE_CACHE,
            SQLITE_ARTIFACT_SOURCE_CACHE_MAX_ENTRIES,
            cache_key,
            cache_path.clone(),
        );
        return Ok(cache_path);
    }

    let mut temp = tempfile::Builder::new()
        .prefix("core-ffx-artifact-db-")
        .suffix(".sqlite")
        .tempfile_in(&cache_dir)
        .map_err(|e| format!("Failed to create temporary SQLite artifact copy: {e}"))?;
    copy_sqlite_artifact_source(byte_source, size, &mut temp)?;
    temp.flush()
        .map_err(|e| format!("Failed to flush temporary SQLite artifact copy: {e}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed to sync temporary SQLite artifact copy: {e}"))?;
    temp.persist(&cache_path)
        .map_err(|e| format!("Failed to persist SQLite artifact cache copy: {}", e.error))?;

    artifact_source_cache_insert(
        &SQLITE_ARTIFACT_SOURCE_CACHE,
        SQLITE_ARTIFACT_SOURCE_CACHE_MAX_ENTRIES,
        cache_key,
        cache_path.clone(),
    );
    tracing::debug!(
        source_id,
        path = %cache_path.display(),
        "Cached SQLite artifact source"
    );
    Ok(cache_path)
}

pub(super) fn copy_sqlite_artifact_source(
    byte_source: &dyn EvidenceByteSource,
    expected_size: u64,
    writer: &mut impl Write,
) -> Result<(), String> {
    let source_id = byte_source.source_ref().display_id();
    copy_artifact_source(
        byte_source,
        expected_size,
        &source_id,
        writer,
        "SQLite artifact",
    )
}

fn table_summaries(tables: &[crate::viewer::document::database_viewer::TableSummary]) -> String {
    let mut values: Vec<String> = tables
        .iter()
        .take(SQLITE_METADATA_NAME_LIMIT)
        .map(|table| {
            format!(
                "{} ({} rows, {} cols)",
                table.name, table.row_count, table.column_count
            )
        })
        .collect();
    if tables.len() > SQLITE_METADATA_NAME_LIMIT {
        values.push(format!(
            "{} more table(s)",
            tables.len() - SQLITE_METADATA_NAME_LIMIT
        ));
    }
    values.join(", ")
}

pub(super) fn sqlite_total_rows(
    tables: &[crate::viewer::document::database_viewer::TableSummary],
) -> i64 {
    tables.iter().fold(0i64, |total, table| {
        total.saturating_add(table.row_count.max(0))
    })
}

fn limited_names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let values: Vec<&str> = names.take(SQLITE_METADATA_NAME_LIMIT).collect();
    values.join(", ")
}
