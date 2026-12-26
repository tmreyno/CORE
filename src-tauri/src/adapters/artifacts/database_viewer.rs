// =============================================================================
// CORE-FFX - Forensic File Explorer
// Database Viewer - SQLite database inspection for forensic analysis
// =============================================================================

mod snapshot;
use rusqlite::types::Value as SqlValue;
#[cfg(test)]
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
pub(crate) use snapshot::DatabaseSnapshot;
use std::path::Path;

use super::error::{DocumentError, DocumentResult};

pub(crate) const MAX_DATABASE_PREVIEW_BYTES: u64 = 512 * 1024 * 1024;
const MAX_DATABASE_PAGE_OFFSET: usize = i64::MAX as usize;
const MAX_SQL_TEXT_DISPLAY_CHARS: usize = 256;

pub(crate) fn ensure_database_preview_size_allowed(path: &Path) -> DocumentResult<()> {
    let size = std::fs::metadata(path).map_err(DocumentError::Io)?.len();
    if size > MAX_DATABASE_PREVIEW_BYTES {
        return Err(DocumentError::Parse(format!(
            "Database file too large for preview: {} bytes > {} bytes",
            size, MAX_DATABASE_PREVIEW_BYTES
        )));
    }
    Ok(())
}

// =============================================================================
// Types
// =============================================================================

/// Overview information about a SQLite database
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub snapshot_id: String,
    pub path: String,
    pub file_size: u64,
    pub page_count: i64,
    pub page_size: i64,
    pub tables: Vec<TableSummary>,
    pub views: Vec<String>,
    pub journal_mode: String,
    pub sqlite_version: String,
    pub wal_status: String,
    pub inactive_journal: bool,
}

/// Summary of a table (name + row count)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSummary {
    pub name: String,
    pub row_count: i64,
    pub column_count: usize,
    pub is_system: bool,
}

/// Column definition
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub index: usize,
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default_value: Option<String>,
    pub is_primary_key: bool,
}

/// Full table schema
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSchema {
    pub snapshot_id: String,
    pub name: String,
    pub columns: Vec<ColumnInfo>,
    pub row_count: i64,
    pub create_sql: Option<String>,
    pub indexes: Vec<String>,
}

/// Paginated row data from a table
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRows {
    pub snapshot_id: String,
    pub table_name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub null_flags: Vec<Vec<bool>>,
    pub total_count: i64,
    pub page: usize,
    pub page_size: usize,
    pub has_more: bool,
}

// =============================================================================
// Helper Functions
// =============================================================================

fn sqlite_error(e: rusqlite::Error) -> DocumentError {
    DocumentError::Parse(format!("SQLite query failed: {e}"))
}

/// Format a SQLite value to a display string
fn format_sql_value(val: &SqlValue) -> String {
    match val {
        SqlValue::Null => "(NULL)".to_string(),
        SqlValue::Integer(i) => i.to_string(),
        SqlValue::Real(f) => format!("{}", f),
        SqlValue::Text(s) => format_sql_text_value(s, MAX_SQL_TEXT_DISPLAY_CHARS),
        SqlValue::Blob(b) => {
            let hex: String = b
                .iter()
                .take(32)
                .map(|byte| format!("{:02x}", byte))
                .collect::<Vec<_>>()
                .join(" ");
            if b.len() > 32 {
                format!("[BLOB] {} ... ({} bytes)", hex, b.len())
            } else {
                format!("[BLOB] {} ({} bytes)", hex, b.len())
            }
        }
    }
}

fn format_sql_text_value(value: &str, max_chars: usize) -> String {
    let char_count = value.chars().count();
    if char_count > max_chars {
        let truncated: String = value.chars().take(max_chars).collect();
        format!("{}... ({} chars)", truncated, char_count)
    } else {
        value.to_string()
    }
}

fn checked_page_offset(page: usize, page_size: usize) -> DocumentResult<usize> {
    let offset = page.checked_mul(page_size).ok_or_else(|| {
        DocumentError::Parse(format!(
            "Database page offset overflow: page {} with page size {}",
            page, page_size
        ))
    })?;

    if offset > MAX_DATABASE_PAGE_OFFSET {
        return Err(DocumentError::Parse(format!(
            "Database page offset too large: {} bytes > {}",
            offset, MAX_DATABASE_PAGE_OFFSET
        )));
    }

    Ok(offset)
}

fn database_has_more(offset: usize, page_size: usize, total_count: i64) -> bool {
    let Ok(total_count) = usize::try_from(total_count.max(0)) else {
        return true;
    };
    offset
        .checked_add(page_size)
        .is_some_and(|next_offset| next_offset < total_count)
}

/// SQLite identifiers can contain punctuation. Double embedded quotes so
/// an identifier stays a single token even when it came from the evidence.
fn sanitize_table_name(name: &str) -> DocumentResult<String> {
    if name.contains('\0') {
        return Err(DocumentError::Parse("Invalid table name".into()));
    }
    Ok(format!(r#""{}""#, name.replace('"', r#""""#)))
}

// =============================================================================
// Public API
// =============================================================================

/// Get overview information about a SQLite database
pub fn get_database_info(path: impl AsRef<Path>) -> DocumentResult<DatabaseInfo> {
    database_info(&DatabaseSnapshot::local(path.as_ref())?)
}

pub(crate) fn database_info(snapshot: &DatabaseSnapshot) -> DocumentResult<DatabaseInfo> {
    let conn = &snapshot.conn;
    let file_size = snapshot.size;
    let status: String = conn
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(sqlite_error)?;
    if status != "ok" {
        return Err(DocumentError::Corrupted("SQLite quick_check failed".into()));
    }

    // Get page count and size
    let page_count: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .map_err(sqlite_error)?;
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .map_err(sqlite_error)?;

    // Get journal mode
    let journal_mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .map_err(sqlite_error)?;

    // Get SQLite version
    let sqlite_version: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .map_err(sqlite_error)?;

    // Get list of tables
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .map_err(|e| DocumentError::Parse(format!("Failed to list tables: {}", e)))?;

    let table_names_iter = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| DocumentError::Parse(format!("Failed to read table names: {}", e)))?;
    let mut table_names = Vec::new();
    for result in table_names_iter {
        table_names.push(
            result
                .map_err(|e| DocumentError::Parse(format!("Failed to read table name: {}", e)))?,
        );
    }

    // Get table summaries with row counts and column counts
    let mut tables = Vec::new();
    for name in &table_names {
        let safe_name = sanitize_table_name(name)?;
        let row_count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {}", safe_name), [], |r| {
                r.get(0)
            })
            .map_err(sqlite_error)?;

        let column_count: usize = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_xinfo(?1) WHERE hidden != 1",
                [name],
                |r| r.get(0),
            )
            .map_err(sqlite_error)?;

        tables.push(TableSummary {
            is_system: name.starts_with("sqlite_"),
            name: name.clone(),
            row_count,
            column_count,
        });
    }

    // Get views
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='view' ORDER BY name")
        .map_err(|e| DocumentError::Parse(format!("Failed to list views: {}", e)))?;

    let view_names_iter = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| DocumentError::Parse(format!("Failed to read view names: {}", e)))?;
    let mut views = Vec::new();
    for result in view_names_iter {
        views.push(
            result.map_err(|e| DocumentError::Parse(format!("Failed to read view name: {}", e)))?,
        );
    }

    Ok(DatabaseInfo {
        snapshot_id: snapshot.snapshot_id(),
        path: snapshot.source_id.clone(),
        wal_status: snapshot.wal_status.clone(),
        inactive_journal: snapshot.journal_sha256.is_some(),
        file_size,
        page_count,
        page_size,
        tables,
        views,
        journal_mode,
        sqlite_version,
    })
}

/// Get the schema of a specific table
pub fn get_table_schema(
    db_path: impl AsRef<Path>,
    table_name: &str,
) -> DocumentResult<TableSchema> {
    table_schema(&DatabaseSnapshot::local(db_path.as_ref())?, table_name)
}

pub(crate) fn table_schema(
    snapshot: &DatabaseSnapshot,
    table_name: &str,
) -> DocumentResult<TableSchema> {
    let conn = &snapshot.conn;
    let safe_name = sanitize_table_name(table_name)?;

    // Include generated columns, as SELECT * does.
    let mut stmt = conn
        .prepare("SELECT * FROM pragma_table_xinfo(?1) WHERE hidden != 1 ORDER BY cid")
        .map_err(|e| DocumentError::Parse(format!("Failed to get table info: {}", e)))?;

    let column_iter = stmt
        .query_map([table_name], |row| {
            Ok(ColumnInfo {
                index: row.get::<_, i32>(0)? as usize,
                name: row.get(1)?,
                data_type: row.get::<_, String>(2)?,
                nullable: row.get::<_, i32>(3)? == 0, // notnull=0 means nullable
                default_value: row.get::<_, Option<String>>(4)?,
                is_primary_key: row.get::<_, i32>(5)? != 0,
            })
        })
        .map_err(|e| DocumentError::Parse(format!("Failed to read column info: {}", e)))?;
    let mut columns = Vec::new();
    for result in column_iter {
        columns.push(
            result
                .map_err(|e| DocumentError::Parse(format!("Failed to read column info: {}", e)))?,
        );
    }

    // Get row count
    let row_count: i64 = conn
        .query_row(&format!("SELECT COUNT(*) FROM {}", safe_name), [], |r| {
            r.get(0)
        })
        .map_err(sqlite_error)?;

    // Get CREATE TABLE statement
    let create_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type IN ('table','view') AND name=?1 COLLATE NOCASE",
            [table_name],
            |r| r.get(0),
        )
        .map_err(sqlite_error)?;

    // Get indexes
    let mut idx_stmt = conn
        .prepare(&format!("PRAGMA index_list({})", safe_name))
        .map_err(|e| DocumentError::Parse(format!("Failed to list indexes: {}", e)))?;

    let index_iter = idx_stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| DocumentError::Parse(format!("Failed to read indexes: {}", e)))?;
    let mut indexes = Vec::new();
    for result in index_iter {
        indexes.push(
            result
                .map_err(|e| DocumentError::Parse(format!("Failed to read index name: {}", e)))?,
        );
    }

    Ok(TableSchema {
        snapshot_id: snapshot.snapshot_id(),
        name: table_name.to_string(),
        columns,
        row_count,
        create_sql,
        indexes,
    })
}

/// Query rows from a table with pagination
pub fn query_table_rows(
    db_path: impl AsRef<Path>,
    table_name: &str,
    page: usize,
    page_size: usize,
) -> DocumentResult<TableRows> {
    table_rows(
        &DatabaseSnapshot::local(db_path.as_ref())?,
        table_name,
        page,
        page_size,
    )
}

pub(crate) fn table_rows(
    snapshot: &DatabaseSnapshot,
    table_name: &str,
    page: usize,
    page_size: usize,
) -> DocumentResult<TableRows> {
    let conn = &snapshot.conn;
    let safe_name = sanitize_table_name(table_name)?;

    // Clamp page_size
    let page_size = page_size.clamp(1, 500);
    let offset = checked_page_offset(page, page_size)?;

    // Get total count
    let total_count: i64 = conn
        .query_row(&format!("SELECT COUNT(*) FROM {}", safe_name), [], |r| {
            r.get(0)
        })
        .map_err(sqlite_error)?;

    // Get column names
    let stmt = conn
        .prepare(&format!("SELECT * FROM {} LIMIT 0", safe_name))
        .map_err(|e| DocumentError::Parse(format!("Failed to prepare query: {}", e)))?;

    let columns: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    drop(stmt);

    // Query rows with pagination
    let sql = format!("SELECT * FROM {} LIMIT ?1 OFFSET ?2", safe_name);
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| DocumentError::Parse(format!("Failed to prepare paginated query: {}", e)))?;

    let col_count = columns.len();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut null_flags = Vec::new();

    let row_iter = stmt
        .query_map(rusqlite::params![page_size as i64, offset as i64], |row| {
            let mut row_data = Vec::with_capacity(col_count);
            let mut nulls = Vec::with_capacity(col_count);
            for i in 0..col_count {
                let val: SqlValue = row.get(i)?;
                nulls.push(matches!(val, SqlValue::Null));
                row_data.push(format_sql_value(&val));
            }
            Ok((row_data, nulls))
        })
        .map_err(|e| DocumentError::Parse(format!("Failed to query rows: {}", e)))?;

    for row_data in row_iter {
        let (values, flags) =
            row_data.map_err(|e| DocumentError::Parse(format!("Failed to read row: {}", e)))?;
        rows.push(values);
        null_flags.push(flags);
    }

    Ok(TableRows {
        snapshot_id: snapshot.snapshot_id(),
        table_name: table_name.to_string(),
        columns,
        rows,
        null_flags,
        total_count,
        page,
        page_size,
        has_more: database_has_more(offset, page_size, total_count),
    })
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Create a temp SQLite DB for testing
    fn create_test_db() -> (tempfile::NamedTempFile, String) {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let path = tmp.path().to_string_lossy().to_string();

        let conn = Connection::open(tmp.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, email TEXT, age INTEGER);
             INSERT INTO users VALUES (1, 'Alice', 'alice@test.com', 30);
             INSERT INTO users VALUES (2, 'Bob', 'bob@test.com', 25);
             INSERT INTO users VALUES (3, 'Charlie', 'charlie@test.com', 35);
             CREATE TABLE logs (id INTEGER PRIMARY KEY, message TEXT, level TEXT);
             INSERT INTO logs VALUES (1, 'System started', 'info');
             CREATE VIEW active_users AS SELECT * FROM users WHERE age > 20;
             CREATE INDEX idx_users_name ON users(name);",
        )
        .unwrap();

        (tmp, path)
    }

    #[test]
    fn test_get_database_info() {
        let (_tmp, path) = create_test_db();
        let info = get_database_info(&path).unwrap();

        assert_eq!(info.tables.len(), 2);
        assert!(info.views.contains(&"active_users".to_string()));
        assert!(info.page_count > 0);
        assert!(info.page_size > 0);
        assert!(!info.sqlite_version.is_empty());

        // Find users table
        let users = info.tables.iter().find(|t| t.name == "users").unwrap();
        assert_eq!(users.row_count, 3);
        assert_eq!(users.column_count, 4);
    }

    #[test]
    fn test_get_table_schema() {
        let (_tmp, path) = create_test_db();
        let schema = get_table_schema(&path, "users").unwrap();

        assert_eq!(schema.name, "users");
        assert_eq!(schema.columns.len(), 4);
        assert_eq!(schema.row_count, 3);
        assert!(schema.create_sql.is_some());

        // Check column info
        let id_col = schema.columns.iter().find(|c| c.name == "id").unwrap();
        assert!(id_col.is_primary_key);
        assert_eq!(id_col.data_type, "INTEGER");

        let name_col = schema.columns.iter().find(|c| c.name == "name").unwrap();
        assert_eq!(name_col.data_type, "TEXT");

        // Check indexes
        assert!(schema.indexes.contains(&"idx_users_name".to_string()));
    }

    #[test]
    fn test_query_table_rows() {
        let (_tmp, path) = create_test_db();
        let rows = query_table_rows(&path, "users", 0, 10).unwrap();

        assert_eq!(rows.table_name, "users");
        assert_eq!(rows.columns.len(), 4);
        assert_eq!(rows.rows.len(), 3);
        assert_eq!(rows.total_count, 3);
        assert_eq!(rows.page, 0);
        assert!(!rows.has_more);

        // Check first row
        assert_eq!(rows.rows[0][0], "1"); // id
        assert_eq!(rows.rows[0][1], "Alice"); // name
    }

    #[test]
    fn test_query_table_rows_pagination() {
        let (_tmp, path) = create_test_db();

        // Page 0 with size 2
        let page0 = query_table_rows(&path, "users", 0, 2).unwrap();
        assert_eq!(page0.rows.len(), 2);
        assert!(page0.has_more);
        assert_eq!(page0.rows[0][1], "Alice");
        assert_eq!(page0.rows[1][1], "Bob");

        // Page 1 with size 2
        let page1 = query_table_rows(&path, "users", 1, 2).unwrap();
        assert_eq!(page1.rows.len(), 1);
        assert!(!page1.has_more);
        assert_eq!(page1.rows[0][1], "Charlie");
    }

    #[test]
    fn query_table_rows_rejects_page_offset_overflow() {
        let (_tmp, path) = create_test_db();

        let err = query_table_rows(&path, "users", usize::MAX, 500).unwrap_err();

        assert!(err.to_string().contains("Database page offset overflow"));
    }

    #[test]
    fn checked_page_offset_rejects_sqlite_offset_overflow() {
        let err = checked_page_offset((i64::MAX as usize / 500) + 1, 500).unwrap_err();

        assert!(err.to_string().contains("Database page offset too large"));
    }

    #[test]
    fn database_has_more_handles_extreme_counts_safely() {
        assert!(database_has_more(0, 500, i64::MAX));
        assert!(!database_has_more(usize::MAX - 1, 500, i64::MAX));
        assert!(!database_has_more(0, 500, -1));
    }

    #[test]
    fn test_format_sql_value_types() {
        assert_eq!(format_sql_value(&SqlValue::Null), "(NULL)");
        assert_eq!(format_sql_value(&SqlValue::Integer(42)), "42");
        assert_eq!(format_sql_value(&SqlValue::Real(1.23)), "1.23");
        assert_eq!(
            format_sql_value(&SqlValue::Text("hello".to_string())),
            "hello"
        );

        let blob = SqlValue::Blob(vec![0xDE, 0xAD, 0xBE, 0xEF]);
        let formatted = format_sql_value(&blob);
        assert!(formatted.contains("[BLOB]"));
        assert!(formatted.contains("de ad be ef"));
    }

    #[test]
    fn test_format_sql_value_long_text() {
        let long_text = "a".repeat(500);
        let formatted = format_sql_value(&SqlValue::Text(long_text));
        assert!(formatted.contains("..."));
        assert!(formatted.contains("500 chars"));
    }

    #[test]
    fn format_sql_text_value_does_not_truncate_multibyte_text_below_char_limit() {
        let value = "é".repeat(MAX_SQL_TEXT_DISPLAY_CHARS);

        let formatted = format_sql_value(&SqlValue::Text(value.clone()));

        assert_eq!(formatted, value);
    }

    #[test]
    fn format_sql_text_value_truncates_multibyte_text_on_char_boundary() {
        let value = "é".repeat(MAX_SQL_TEXT_DISPLAY_CHARS + 1);

        let formatted = format_sql_value(&SqlValue::Text(value));

        assert!(formatted.ends_with("... (257 chars)"));
        assert_eq!(
            formatted
                .trim_end_matches("... (257 chars)")
                .chars()
                .count(),
            MAX_SQL_TEXT_DISPLAY_CHARS
        );
    }

    #[test]
    fn test_sanitize_table_name_valid() {
        assert!(sanitize_table_name("users").is_ok());
        assert!(sanitize_table_name("my_table").is_ok());
        assert!(sanitize_table_name("table123").is_ok());
        assert!(sanitize_table_name("schema.table").is_ok());
    }

    #[test]
    fn quotes_identifiers_without_interpreting_punctuation() {
        assert_eq!(sanitize_table_name("a\"b").unwrap(), r#""a""b""#);
        assert!(sanitize_table_name("bad\0name").is_err());
        let (_tmp, path) = create_test_db();
        assert!(query_table_rows(&path, "users; DROP TABLE", 0, 10).is_err());
        assert!(get_table_schema(&path, "users").is_ok());
    }

    #[test]
    fn test_get_database_info_nonexistent() {
        let result = get_database_info("/nonexistent/file.db");
        assert!(result.is_err());
    }

    #[test]
    fn test_get_table_schema_nonexistent_table() {
        let (_tmp, path) = create_test_db();
        let result = get_table_schema(&path, "nonexistent_table");
        assert!(result.is_err());
    }

    #[test]
    fn missing_header_cannot_claim_an_empty_database() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        assert!(get_database_info(tmp.path()).is_err());
    }

    #[test]
    fn test_database_with_blob_data() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE blobs (id INTEGER PRIMARY KEY, data BLOB);
             INSERT INTO blobs VALUES (1, X'DEADBEEF');",
        )
        .unwrap();
        drop(conn);

        let rows = query_table_rows(tmp.path(), "blobs", 0, 10).unwrap();
        assert_eq!(rows.rows.len(), 1);
        assert!(rows.rows[0][1].contains("[BLOB]"));
    }

    #[test]
    fn test_database_with_null_values() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let conn = Connection::open(tmp.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE nullable (id INTEGER, value TEXT);
             INSERT INTO nullable VALUES (1, NULL);
             INSERT INTO nullable VALUES (NULL, 'test');",
        )
        .unwrap();
        drop(conn);

        let rows = query_table_rows(tmp.path(), "nullable", 0, 10).unwrap();
        assert_eq!(rows.rows.len(), 2);
        assert_eq!(rows.rows[0][1], "(NULL)");
        assert_eq!(rows.rows[1][0], "(NULL)");
        assert_eq!(rows.null_flags, vec![vec![false, true], vec![true, false]]);
    }

    #[test]
    fn database_preview_rejects_sparse_oversized_file_before_open() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        tmp.write_all(b"SQLite format 3\0").unwrap();
        tmp.as_file_mut()
            .set_len(MAX_DATABASE_PREVIEW_BYTES + 1)
            .unwrap();

        let err = get_database_info(tmp.path()).unwrap_err();

        assert!(err.to_string().contains("Database file too large"));
    }
}
