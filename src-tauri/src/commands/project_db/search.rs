// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for reports, saved searches, recent searches, case documents,
//! and UI state.

use super::with_project_db;
use crate::project_db::{
    DbCaseDocument, DbRecentSearch, DbReportRecord, DbSavedSearch, ProjectDatabase,
};

const MAX_SEARCH_RESPONSE_ROWS: usize = 10_000;
const MAX_SEARCH_FIELD_CHARS: usize = 4096;
const MAX_SEARCH_BODY_CHARS: usize = 16_384;
const MAX_SEARCH_CONFIG_CHARS: usize = 65_536;
const MAX_SEARCH_JSON_DEPTH: usize = 4;
const MAX_SEARCH_JSON_ITEMS: usize = 256;
const SEARCH_TRUNCATED_SUFFIX: &str = "... [truncated]";

// =============================================================================
// Report Commands
// =============================================================================

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportProjectScope {
    project_id: String,
    project_path: std::path::PathBuf,
    session_id: String,
    user: String,
}

impl ReportProjectScope {
    fn check_session(&self, db: &ProjectDatabase) -> rusqlite::Result<()> {
        let valid = db.path() == ProjectDatabase::db_path_for_project(&self.project_path)
            && self.project_path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("cffx"))
            && !self.project_id.trim().is_empty()
            && !self.session_id.trim().is_empty()
            && !self.user.trim().is_empty()
            && db.conn.lock().query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE session_id=?1 AND user=?2 AND ended_at IS NULL)
                    AND EXISTS(SELECT 1 FROM schema_meta WHERE key='project_id' AND value=?3)",
                rusqlite::params![self.session_id, self.user, self.project_id],
                |row| row.get::<_, bool>(0),
            )?;
        if !valid {
            return Err(rusqlite::Error::InvalidParameterName(
                "The original report project session is no longer active".into(),
            ));
        }
        Ok(())
    }

    /// Render outside the registry lock. Recheck the saved identity and pin the
    /// original open instance through publication and its history update.
    #[cfg(feature = "flavor-review")]
    pub(crate) fn with_output<T>(
        &self,
        label: &str,
        stage: impl FnOnce() -> Result<T, String>,
        publish: impl FnOnce(&ProjectDatabase, T) -> Result<(), String>,
    ) -> Result<(), String> {
        let check_identity = || -> Result<(), String> {
            let text =
                crate::project::read_project_json_with_limit(&self.project_path, "report project")?;
            let identity = crate::project::parse_manifest(&text).map_err(|e| e.to_string())?;
            if identity.project_id != self.project_id {
                return Err("The report project identifier changed".into());
            }
            Ok(())
        };
        let owner = super::ProjectOwner::capture(label)?;
        owner.with(|db| self.check_session(db))?;
        check_identity()?;
        let staged = stage()?;
        check_identity()?;
        owner.with(|db| {
            self.check_session(db)?;
            Ok(publish(db, staged))
        })?
    }
}

/// Validate and use the same database under the window registry lock. The
/// shared commands are also used outside the report wizard, without a scope.
pub(crate) fn with_report_db<T>(
    label: &str,
    scope: Option<ReportProjectScope>,
    work: impl FnOnce(&ProjectDatabase) -> rusqlite::Result<T>,
) -> Result<T, String> {
    with_project_db(label, |db| {
        if let Some(scope) = scope {
            scope.check_session(db)?;
        }
        work(db)
    })
}

/// Insert a report record.
#[tauri::command]
pub fn project_db_insert_report(
    window: tauri::Window,
    report: DbReportRecord,
    report_scope: Option<ReportProjectScope>,
) -> Result<(), String> {
    let report = bounded_report_record(report);
    let scoped = report_scope.is_some();
    with_report_db(window.label(), report_scope, |db| {
        if scoped {
            acknowledge_report(db, &report)
        } else {
            db.insert_report(&report)
        }
    })
}

/// The scoped writer already committed this history. IPC retries may confirm
/// that exact completion but cannot fabricate one, or overwrite a failure.
fn acknowledge_report(db: &ProjectDatabase, report: &DbReportRecord) -> rusqlite::Result<()> {
    if report.status == "completed" {
        // Optional revision data stays out of the renderer. Attach it once,
        // only to the exact completed row from this invocation.
        let changed = db.conn.lock().execute(
            "UPDATE reports SET config=?8 WHERE id=?1 AND title=?2 AND report_type=?3
                AND format=?4 AND output_path=?5 AND generated_at=?6 AND generated_by=?7
                AND (config IS NULL OR config IS ?8) AND status='completed' AND error IS NULL",
            rusqlite::params![
                report.id,
                report.title,
                report.report_type,
                report.format,
                report.output_path,
                report.generated_at,
                report.generated_by,
                report.config
            ],
        )?;
        return if changed == 1 {
            Ok(())
        } else {
            Err(rusqlite::Error::QueryReturnedNoRows)
        };
    }
    if report.status != "failed" {
        return Err(rusqlite::Error::InvalidParameterName(
            "Invalid report status".into(),
        ));
    }
    // Native failures after reservation have a richer diagnostic. Failures
    // before reservation (validation, picker, rendering) still need a row.
    let recorded: bool = db.conn.lock().query_row(
        "SELECT EXISTS(SELECT 1 FROM reports WHERE id=?1 AND status='failed'
            AND title=?2 AND report_type=?3 AND format=?4 AND generated_by=?5)",
        rusqlite::params![
            report.id,
            report.title,
            report.report_type,
            report.format,
            report.generated_by
        ],
        |row| row.get(0),
    )?;
    if recorded {
        Ok(())
    } else {
        db.insert_report(report)
    }
}

/// Open only existing report documents. Do not grant general opener access.
#[tauri::command]
pub fn open_report_document(window: tauri::Window, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let file = std::path::Path::new(&path)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let ext = file
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !file.is_file()
        || !matches!(
            ext.as_str(),
            "pdf" | "docx" | "html" | "md" | "txt" | "json" | "csv"
        )
    {
        return Err("Reveal this output in its folder to inspect it.".into());
    }
    window
        .opener()
        .open_path(file.to_string_lossy().to_string(), None::<String>)
        .map_err(|e| e.to_string())
}

/// Get all reports.
#[tauri::command]
pub fn project_db_get_reports(window: tauri::Window) -> Result<Vec<DbReportRecord>, String> {
    with_project_db(window.label(), |db| db.get_reports()).map(|reports| {
        reports
            .into_iter()
            .take(MAX_SEARCH_RESPONSE_ROWS)
            .map(bounded_report_record)
            .collect()
    })
}

// =============================================================================
// Search Commands
// =============================================================================

/// Insert or update a saved search.
#[tauri::command]
pub fn project_db_upsert_saved_search(
    window: tauri::Window,
    search: DbSavedSearch,
) -> Result<(), String> {
    let search = bounded_saved_search(search);
    with_project_db(window.label(), |db| db.upsert_saved_search(&search))
}

/// Get all saved searches.
#[tauri::command]
pub fn project_db_get_saved_searches(window: tauri::Window) -> Result<Vec<DbSavedSearch>, String> {
    with_project_db(window.label(), |db| db.get_saved_searches()).map(|searches| {
        searches
            .into_iter()
            .take(MAX_SEARCH_RESPONSE_ROWS)
            .map(bounded_saved_search)
            .collect()
    })
}

/// Insert or update a recent search.
#[tauri::command]
pub fn project_db_insert_recent_search(
    window: tauri::Window,
    search: DbRecentSearch,
) -> Result<(), String> {
    let search = bounded_recent_search(search);
    with_project_db(window.label(), |db| db.insert_recent_search(&search))
}

// =============================================================================
// Case Document Commands
// =============================================================================

/// Insert or update a case document.
#[tauri::command]
pub fn project_db_upsert_case_document(
    window: tauri::Window,
    doc: DbCaseDocument,
) -> Result<(), String> {
    let doc = bounded_case_document(doc);
    with_project_db(window.label(), |db| db.upsert_case_document(&doc))
}

/// Get all case documents.
#[tauri::command]
pub fn project_db_get_case_documents(window: tauri::Window) -> Result<Vec<DbCaseDocument>, String> {
    with_project_db(window.label(), |db| db.get_case_documents()).map(|docs| {
        docs.into_iter()
            .take(MAX_SEARCH_RESPONSE_ROWS)
            .map(bounded_case_document)
            .collect()
    })
}

// =============================================================================
// UI State Commands
// =============================================================================

/// Set a UI state value.
#[tauri::command]
pub fn project_db_set_ui_state(
    window: tauri::Window,
    key: String,
    value: String,
) -> Result<(), String> {
    let key = truncate_search_text(&key, MAX_SEARCH_FIELD_CHARS);
    let value = bounded_search_json_or_text(&value, MAX_SEARCH_CONFIG_CHARS);
    with_project_db(window.label(), |db| db.set_ui_state(&key, &value))
}

/// Get a UI state value.
#[tauri::command]
pub fn project_db_get_ui_state(
    window: tauri::Window,
    key: String,
) -> Result<Option<String>, String> {
    with_project_db(window.label(), |db| db.get_ui_state(&key)).map(|value| {
        value.map(|value| bounded_search_json_or_text(&value, MAX_SEARCH_CONFIG_CHARS))
    })
}

pub(crate) fn bounded_report_record(mut report: DbReportRecord) -> DbReportRecord {
    report.id = truncate_search_text(&report.id, MAX_SEARCH_FIELD_CHARS);
    report.title = truncate_search_text(&report.title, MAX_SEARCH_FIELD_CHARS);
    report.report_type = truncate_search_text(&report.report_type, MAX_SEARCH_FIELD_CHARS);
    report.format = truncate_search_text(&report.format, MAX_SEARCH_FIELD_CHARS);
    report.output_path = report
        .output_path
        .map(|value| truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS));
    report.generated_at = truncate_search_text(&report.generated_at, MAX_SEARCH_FIELD_CHARS);
    report.generated_by = truncate_search_text(&report.generated_by, MAX_SEARCH_FIELD_CHARS);
    report.status = truncate_search_text(&report.status, MAX_SEARCH_FIELD_CHARS);
    report.error = report
        .error
        .map(|value| truncate_search_text(&value, MAX_SEARCH_BODY_CHARS));
    report.config = report
        .config
        .map(|value| bounded_search_json_or_text(&value, MAX_SEARCH_CONFIG_CHARS));
    report
}

fn bounded_saved_search(mut search: DbSavedSearch) -> DbSavedSearch {
    search.id = truncate_search_text(&search.id, MAX_SEARCH_FIELD_CHARS);
    search.name = truncate_search_text(&search.name, MAX_SEARCH_FIELD_CHARS);
    search.query = truncate_search_text(&search.query, MAX_SEARCH_BODY_CHARS);
    search.search_type = truncate_search_text(&search.search_type, MAX_SEARCH_FIELD_CHARS);
    search.scope = bounded_search_json_or_text(&search.scope, MAX_SEARCH_CONFIG_CHARS);
    search.created_at = truncate_search_text(&search.created_at, MAX_SEARCH_FIELD_CHARS);
    search.last_used = search
        .last_used
        .map(|value| truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS));
    search
}

fn bounded_recent_search(mut search: DbRecentSearch) -> DbRecentSearch {
    search.query = truncate_search_text(&search.query, MAX_SEARCH_BODY_CHARS);
    search.timestamp = truncate_search_text(&search.timestamp, MAX_SEARCH_FIELD_CHARS);
    search
}

fn bounded_case_document(mut doc: DbCaseDocument) -> DbCaseDocument {
    doc.id = truncate_search_text(&doc.id, MAX_SEARCH_FIELD_CHARS);
    doc.path = truncate_search_text(&doc.path, MAX_SEARCH_FIELD_CHARS);
    doc.filename = truncate_search_text(&doc.filename, MAX_SEARCH_FIELD_CHARS);
    doc.document_type = truncate_search_text(&doc.document_type, MAX_SEARCH_FIELD_CHARS);
    doc.format = truncate_search_text(&doc.format, MAX_SEARCH_FIELD_CHARS);
    doc.case_number = doc
        .case_number
        .map(|value| truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS));
    doc.evidence_id = doc
        .evidence_id
        .map(|value| truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS));
    doc.modified = doc
        .modified
        .map(|value| truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS));
    doc.discovered_at = truncate_search_text(&doc.discovered_at, MAX_SEARCH_FIELD_CHARS);
    doc
}

fn truncate_search_text(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let suffix_chars = SEARCH_TRUNCATED_SUFFIX.chars().count();
    let keep_chars = max_chars.saturating_sub(suffix_chars);
    let end = value
        .char_indices()
        .nth(keep_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    let mut truncated = String::with_capacity(end + SEARCH_TRUNCATED_SUFFIX.len());
    truncated.push_str(&value[..end]);
    truncated.push_str(SEARCH_TRUNCATED_SUFFIX);
    truncated
}

fn bounded_search_json_or_text(value: &str, max_chars: usize) -> String {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(value) else {
        return truncate_search_text(value, max_chars);
    };
    let bounded = bounded_search_json_value(json, 0);
    let Ok(serialized) = serde_json::to_string(&bounded) else {
        return "{\"truncated\":true}".to_string();
    };

    if serialized.chars().count() <= max_chars {
        serialized
    } else {
        "{\"truncated\":true}".to_string()
    }
}

fn bounded_search_json_value(value: serde_json::Value, depth: usize) -> serde_json::Value {
    if depth >= MAX_SEARCH_JSON_DEPTH {
        return serde_json::Value::String(SEARCH_TRUNCATED_SUFFIX.to_string());
    }

    match value {
        serde_json::Value::String(value) => {
            serde_json::Value::String(truncate_search_text(&value, MAX_SEARCH_FIELD_CHARS))
        }
        serde_json::Value::Array(values) => serde_json::Value::Array(
            values
                .into_iter()
                .take(MAX_SEARCH_JSON_ITEMS)
                .map(|value| bounded_search_json_value(value, depth + 1))
                .collect(),
        ),
        serde_json::Value::Object(object) => {
            let mut bounded = serde_json::Map::new();
            for (key, value) in object.into_iter().take(MAX_SEARCH_JSON_ITEMS) {
                bounded.insert(
                    truncate_search_text(&key, MAX_SEARCH_FIELD_CHARS),
                    bounded_search_json_value(value, depth + 1),
                );
            }
            serde_json::Value::Object(bounded)
        }
        value @ (serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)) => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_scope_rejects_other_databases_examiners_and_closed_sessions() {
        let folder = tempfile::tempdir().unwrap();
        let mut scope = ReportProjectScope {
            project_id: "A".into(),
            project_path: folder.path().join("a.cffx"),
            session_id: "a1".into(),
            user: "examiner".into(),
        };
        let db =
            ProjectDatabase::open_for_project(&scope.project_path.with_extension("ffxdb"), "A")
                .unwrap();
        db.conn.lock().execute_batch(
            "INSERT INTO users(username,first_access,last_access) VALUES('examiner','now','now');
             INSERT INTO sessions(session_id,user,started_at,app_version) VALUES('a1','examiner','now','1');"
        ).unwrap();
        scope.check_session(&db).unwrap();
        scope.project_id = "B".into();
        assert!(scope.check_session(&db).is_err());
        scope.project_id = "A".into();
        scope.project_path = folder.path().join("b.cffx");
        assert!(scope.check_session(&db).is_err());
        scope.project_path = folder.path().join("a.cffx");
        scope.user = "other".into();
        assert!(scope.check_session(&db).is_err());
        scope.user = "examiner".into();
        scope.session_id = "a2".into();
        assert!(scope.check_session(&db).is_err());
        scope.session_id = "a1".into();
        db.conn
            .lock()
            .execute("UPDATE sessions SET ended_at='closed'", [])
            .unwrap();
        assert!(scope.check_session(&db).is_err());
    }

    #[cfg(feature = "flavor-review")]
    #[test]
    fn legacy_report_rechecks_project_instance_after_rendering() {
        use crate::storage::sessions::replace_test_database;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.cffx");
        let mut project = serde_json::to_value(crate::project::FFXProject::new(".")).unwrap();
        project.as_object_mut().unwrap().remove("project_id");
        let text = project.to_string();
        std::fs::write(&path, &text).unwrap();
        let scope = ReportProjectScope {
            project_id: crate::project::parse_manifest(&text).unwrap().project_id,
            project_path: path.clone(),
            session_id: "a1".into(),
            user: "examiner".into(),
        };
        let open = || {
            ProjectDatabase::open_for_project(&path.with_extension("ffxdb"), &scope.project_id)
                .unwrap()
        };
        let db = open();
        db.conn.lock().execute_batch(
            "INSERT INTO users(username,first_access,last_access) VALUES('examiner','now','now');
             INSERT INTO sessions(session_id,user,started_at,app_version) VALUES('a1','examiner','now','1');"
        ).unwrap();
        let label = "report-render-reopen";
        replace_test_database(label, Some(db));
        scope.with_output(label, || Ok(()), |_, _| Ok(())).unwrap();
        let result = scope.with_output(
            label,
            || {
                let replacement = open();
                replace_test_database(label, Some(replacement));
                Ok(())
            },
            |_, _| panic!("must not publish against a reopened instance"),
        );
        replace_test_database(label, None);
        assert!(result.unwrap_err().contains("project changed"));
    }

    #[test]
    fn report_acknowledgment_cannot_create_complete_or_rewrite_history() {
        let dir = tempfile::tempdir().unwrap();
        let db = ProjectDatabase::open(&dir.path().join("case.ffxdb")).unwrap();
        let mut row = DbReportRecord {
            id: "report".into(),
            title: "Test".into(),
            report_type: "detailed".into(),
            format: "pdf".into(),
            output_path: Some("/example.pdf".into()),
            generated_at: "2026-01-01T00:00:00Z".into(),
            generated_by: "examiner".into(),
            status: "completed".into(),
            error: None,
            config: None,
        };
        assert!(acknowledge_report(&db, &row).is_err());
        db.insert_report(&row).unwrap();
        row.config = Some("draft".into());
        acknowledge_report(&db, &row).unwrap();
        acknowledge_report(&db, &row).unwrap();
        row.config = Some("changed".into());
        assert!(acknowledge_report(&db, &row).is_err());
        row.status = "failed".into();
        assert!(acknowledge_report(&db, &row).is_err());
        row.id = "failed".into();
        acknowledge_report(&db, &row).unwrap();
        acknowledge_report(&db, &row).unwrap();
        row.status = "completed".into();
        assert!(acknowledge_report(&db, &row).is_err());
        let rows = db.get_reports().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .any(|r| r.status == "completed" && r.config.as_deref() == Some("draft")));
    }

    #[test]
    fn bounded_report_record_caps_config_error_and_paths() {
        let report = DbReportRecord {
            id: "report-1".to_string(),
            title: "t".repeat(MAX_SEARCH_FIELD_CHARS + 32),
            report_type: "forensic".to_string(),
            format: "pdf".to_string(),
            output_path: Some("p".repeat(MAX_SEARCH_FIELD_CHARS + 32)),
            generated_at: "2026-02-16T10:00:00Z".to_string(),
            generated_by: "analyst".to_string(),
            status: "complete".to_string(),
            error: Some("e".repeat(MAX_SEARCH_BODY_CHARS + 32)),
            config: Some(
                serde_json::json!({
                    "sections": (0..(MAX_SEARCH_JSON_ITEMS + 10)).collect::<Vec<_>>(),
                    "deep": {"a": {"b": {"c": {"d": "too deep"}}}}
                })
                .to_string(),
            ),
        };

        let bounded = bounded_report_record(report);

        assert_eq!(bounded.title.chars().count(), MAX_SEARCH_FIELD_CHARS);
        assert_eq!(
            bounded.output_path.as_deref().unwrap().chars().count(),
            MAX_SEARCH_FIELD_CHARS
        );
        assert_eq!(
            bounded.error.as_deref().unwrap().chars().count(),
            MAX_SEARCH_BODY_CHARS
        );
        let config: serde_json::Value =
            serde_json::from_str(bounded.config.as_deref().unwrap()).unwrap();
        assert_eq!(
            config["sections"].as_array().unwrap().len(),
            MAX_SEARCH_JSON_ITEMS
        );
        assert!(bounded
            .config
            .as_deref()
            .unwrap()
            .contains(SEARCH_TRUNCATED_SUFFIX));
    }

    #[test]
    fn bounded_saved_and_recent_search_cap_queries() {
        let saved = DbSavedSearch {
            id: "search-1".to_string(),
            name: "n".repeat(MAX_SEARCH_FIELD_CHARS + 32),
            query: "q".repeat(MAX_SEARCH_BODY_CHARS + 32),
            search_type: "fts".to_string(),
            is_regex: false,
            case_sensitive: false,
            scope: serde_json::json!((0..(MAX_SEARCH_JSON_ITEMS + 10)).collect::<Vec<_>>())
                .to_string(),
            created_at: "2026-02-16T10:00:00Z".to_string(),
            use_count: 0,
            last_used: None,
        };
        let recent = DbRecentSearch {
            query: "r".repeat(MAX_SEARCH_BODY_CHARS + 32),
            timestamp: "2026-02-16T10:00:00Z".to_string(),
            result_count: 10,
        };

        let bounded_saved = bounded_saved_search(saved);
        let bounded_recent = bounded_recent_search(recent);

        assert_eq!(bounded_saved.name.chars().count(), MAX_SEARCH_FIELD_CHARS);
        assert_eq!(bounded_saved.query.chars().count(), MAX_SEARCH_BODY_CHARS);
        assert_eq!(bounded_recent.query.chars().count(), MAX_SEARCH_BODY_CHARS);
        let scope: serde_json::Value = serde_json::from_str(&bounded_saved.scope).unwrap();
        assert_eq!(scope.as_array().unwrap().len(), MAX_SEARCH_JSON_ITEMS);
    }

    #[test]
    fn bounded_case_document_caps_path_fields() {
        let doc = DbCaseDocument {
            id: "doc-1".to_string(),
            path: "p".repeat(MAX_SEARCH_FIELD_CHARS + 32),
            filename: "f".repeat(MAX_SEARCH_FIELD_CHARS + 32),
            document_type: "report".to_string(),
            size: 1024,
            format: "pdf".to_string(),
            case_number: Some("c".repeat(MAX_SEARCH_FIELD_CHARS + 32)),
            evidence_id: Some("ev-1".to_string()),
            modified: None,
            discovered_at: "2026-02-16T10:00:00Z".to_string(),
        };

        let bounded = bounded_case_document(doc);

        assert_eq!(bounded.path.chars().count(), MAX_SEARCH_FIELD_CHARS);
        assert_eq!(bounded.filename.chars().count(), MAX_SEARCH_FIELD_CHARS);
        assert_eq!(
            bounded.case_number.as_deref().unwrap().chars().count(),
            MAX_SEARCH_FIELD_CHARS
        );
    }

    #[test]
    fn bounded_ui_state_preserves_valid_json_and_caps_text() {
        let json = serde_json::json!({
            "items": (0..(MAX_SEARCH_JSON_ITEMS + 10)).collect::<Vec<_>>()
        })
        .to_string();
        let bounded_json = bounded_search_json_or_text(&json, MAX_SEARCH_CONFIG_CHARS);
        let value: serde_json::Value = serde_json::from_str(&bounded_json).unwrap();

        assert_eq!(
            value["items"].as_array().unwrap().len(),
            MAX_SEARCH_JSON_ITEMS
        );

        let text = bounded_search_json_or_text(
            &"x".repeat(MAX_SEARCH_CONFIG_CHARS + 32),
            MAX_SEARCH_CONFIG_CHARS,
        );
        assert_eq!(text.chars().count(), MAX_SEARCH_CONFIG_CHARS);
        assert!(text.ends_with(SEARCH_TRUNCATED_SUFFIX));
    }
}
