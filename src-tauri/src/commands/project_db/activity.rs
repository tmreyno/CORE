// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for activity log, session, and user operations.

use super::with_project_db;
use crate::project_db::{ActivityQuery, DbActivityEntry, DbProjectSession, DbProjectUser};

const MAX_ACTIVITY_RESPONSE_ROWS: i64 = 10_000;
const MAX_ACTIVITY_FIELD_CHARS: usize = 4096;
const MAX_ACTIVITY_DETAILS_CHARS: usize = 65_536;
const ACTIVITY_TRUNCATED_SUFFIX: &str = "... [truncated]";

// =============================================================================
// Activity Log Commands
// =============================================================================

/// Insert a new activity log entry.
#[tauri::command]
pub fn project_db_insert_activity(
    window: tauri::Window,
    entry: DbActivityEntry,
) -> Result<(), String> {
    validate_activity(&entry)?;
    with_project_db(window.label(), |db| {
        db.insert_activity(&entry)?;
        crate::logging::record_project_activity(window.label(), &entry);
        Ok(())
    })
}

/// Query activity log with filters.
#[tauri::command]
pub fn project_db_query_activities(
    window: tauri::Window,
    query: ActivityQuery,
) -> Result<Vec<DbActivityEntry>, String> {
    let query = checked_query(query)?;
    let entries = with_project_db(window.label(), |db| db.query_activities(&query))?;
    entries.iter().try_for_each(validate_activity)?;
    Ok(entries)
}

/// Get total activity count, optionally filtered by category.
#[tauri::command]
pub fn project_db_count_activities(
    window: tauri::Window,
    category: Option<String>,
) -> Result<i64, String> {
    check_activity_text(
        category.as_deref().unwrap_or_default(),
        MAX_ACTIVITY_FIELD_CHARS,
    )?;
    with_project_db(window.label(), |db| {
        db.count_activities(category.as_deref())
    })
}

// =============================================================================
// Session Commands
// =============================================================================

/// Insert or update a session.
#[tauri::command]
pub fn project_db_upsert_session(
    window: tauri::Window,
    session: DbProjectSession,
) -> Result<(), String> {
    let session = bounded_project_session(session);
    with_project_db(window.label(), |db| db.upsert_session(&session))
}

/// Get all sessions.
#[tauri::command]
pub fn project_db_get_sessions(window: tauri::Window) -> Result<Vec<DbProjectSession>, String> {
    with_project_db(window.label(), |db| {
        db.get_sessions().map(|sessions| {
            sessions
                .into_iter()
                .take(MAX_ACTIVITY_RESPONSE_ROWS as usize)
                .map(bounded_project_session)
                .collect()
        })
    })
}

/// End a session (set ended_at and duration).
#[tauri::command]
pub fn project_db_end_session(
    window: tauri::Window,
    session_id: String,
    summary: Option<String>,
) -> Result<(), String> {
    let session_id = truncate_activity_text(&session_id, MAX_ACTIVITY_FIELD_CHARS);
    let summary = summary.map(|value| truncate_activity_text(&value, MAX_ACTIVITY_DETAILS_CHARS));
    with_project_db(window.label(), |db| {
        db.end_session(&session_id, summary.as_deref())
    })
}

// =============================================================================
// User Commands
// =============================================================================

/// Insert or update a user.
#[tauri::command]
pub fn project_db_upsert_user(window: tauri::Window, user: DbProjectUser) -> Result<(), String> {
    let user = bounded_project_user(user);
    with_project_db(window.label(), |db| db.upsert_user(&user))
}

/// Get all users.
#[tauri::command]
pub fn project_db_get_users(window: tauri::Window) -> Result<Vec<DbProjectUser>, String> {
    with_project_db(window.label(), |db| {
        db.get_users().map(|users| {
            users
                .into_iter()
                .take(MAX_ACTIVITY_RESPONSE_ROWS as usize)
                .map(bounded_project_user)
                .collect()
        })
    })
}

fn check_activity_text(value: &str, limit: usize) -> Result<(), String> {
    if value.chars().nth(limit).is_some() {
        return Err(format!("Activity field exceeds {limit} characters"));
    }
    Ok(())
}

fn checked_query(mut query: ActivityQuery) -> Result<ActivityQuery, String> {
    for value in [
        &query.category,
        &query.user,
        &query.since,
        &query.until,
        &query.search,
    ]
    .into_iter()
    .flatten()
    {
        check_activity_text(value, MAX_ACTIVITY_FIELD_CHARS)?;
    }
    check_activity_text(
        query.file_path.as_deref().unwrap_or_default(),
        MAX_ACTIVITY_DETAILS_CHARS,
    )?;
    query.limit = Some(
        query
            .limit
            .unwrap_or(MAX_ACTIVITY_RESPONSE_ROWS)
            .clamp(0, MAX_ACTIVITY_RESPONSE_ROWS),
    );
    query.offset = query.offset.map(|value| value.max(0));
    Ok(query)
}

fn validate_activity(entry: &DbActivityEntry) -> Result<(), String> {
    for value in [
        &entry.id,
        &entry.timestamp,
        &entry.user,
        &entry.category,
        &entry.action,
    ] {
        check_activity_text(value, MAX_ACTIVITY_FIELD_CHARS)?;
    }
    for value in [
        Some(&entry.description),
        entry.file_path.as_ref(),
        entry.details.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        check_activity_text(value, MAX_ACTIVITY_DETAILS_CHARS)?;
    }
    Ok(())
}

fn bounded_project_session(mut session: DbProjectSession) -> DbProjectSession {
    session.session_id = truncate_activity_text(&session.session_id, MAX_ACTIVITY_FIELD_CHARS);
    session.user = truncate_activity_text(&session.user, MAX_ACTIVITY_FIELD_CHARS);
    session.started_at = truncate_activity_text(&session.started_at, MAX_ACTIVITY_FIELD_CHARS);
    session.ended_at = session
        .ended_at
        .map(|value| truncate_activity_text(&value, MAX_ACTIVITY_FIELD_CHARS));
    session.hostname = session
        .hostname
        .map(|value| truncate_activity_text(&value, MAX_ACTIVITY_FIELD_CHARS));
    session.app_version = truncate_activity_text(&session.app_version, MAX_ACTIVITY_FIELD_CHARS);
    session.summary = session
        .summary
        .map(|value| truncate_activity_text(&value, MAX_ACTIVITY_DETAILS_CHARS));
    session
}

fn bounded_project_user(mut user: DbProjectUser) -> DbProjectUser {
    user.username = truncate_activity_text(&user.username, MAX_ACTIVITY_FIELD_CHARS);
    user.display_name = user
        .display_name
        .map(|value| truncate_activity_text(&value, MAX_ACTIVITY_FIELD_CHARS));
    user.hostname = user
        .hostname
        .map(|value| truncate_activity_text(&value, MAX_ACTIVITY_FIELD_CHARS));
    user.first_access = truncate_activity_text(&user.first_access, MAX_ACTIVITY_FIELD_CHARS);
    user.last_access = truncate_activity_text(&user.last_access, MAX_ACTIVITY_FIELD_CHARS);
    user
}

fn truncate_activity_text(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let keep_chars = max_chars.saturating_sub(ACTIVITY_TRUNCATED_SUFFIX.chars().count());
    let mut truncated: String = value.chars().take(keep_chars).collect();
    truncated.push_str(ACTIVITY_TRUNCATED_SUFFIX);
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repeated(len: usize) -> String {
        "x".repeat(len)
    }

    #[test]
    fn activity_query_caps_paging_but_rejects_overlong_filters() {
        let mut query = checked_query(ActivityQuery {
            limit: Some(MAX_ACTIVITY_RESPONSE_ROWS + 1),
            offset: Some(-20),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(query.limit, Some(MAX_ACTIVITY_RESPONSE_ROWS));
        assert_eq!(query.offset, Some(0));
        query.file_path = Some(repeated(MAX_ACTIVITY_DETAILS_CHARS + 1));
        assert!(checked_query(query).is_err());
        let default_query = checked_query(ActivityQuery::default()).unwrap();
        assert_eq!(default_query.limit, Some(MAX_ACTIVITY_RESPONSE_ROWS));
        assert_eq!(default_query.offset, None);
    }

    #[test]
    fn refuses_to_clip_immutable_activity() {
        let mut entry = DbActivityEntry {
            id: "id".into(),
            user: "examiner".into(),
            timestamp: "2026-02-16T10:00:00Z".into(),
            category: "analysis".into(),
            action: "extract".into(),
            description: "file".into(),
            file_path: Some(repeated(MAX_ACTIVITY_DETAILS_CHARS)),
            details: None,
        };
        validate_activity(&entry).unwrap();
        entry.details = Some(repeated(MAX_ACTIVITY_DETAILS_CHARS + 1));
        assert!(validate_activity(&entry).is_err());
        entry.details = None;
        entry.user = repeated(MAX_ACTIVITY_FIELD_CHARS + 1);
        assert!(validate_activity(&entry).is_err());
    }

    #[test]
    fn bounded_session_and_user_caps_metadata() {
        let session = bounded_project_session(DbProjectSession {
            session_id: repeated(MAX_ACTIVITY_FIELD_CHARS + 8),
            user: "examiner".to_string(),
            started_at: "2026-02-16T10:00:00Z".to_string(),
            ended_at: Some(repeated(MAX_ACTIVITY_FIELD_CHARS + 8)),
            duration_seconds: Some(10),
            hostname: Some(repeated(MAX_ACTIVITY_FIELD_CHARS + 8)),
            app_version: "0.1.112".to_string(),
            summary: Some(repeated(MAX_ACTIVITY_DETAILS_CHARS + 8)),
        });
        let user = bounded_project_user(DbProjectUser {
            username: repeated(MAX_ACTIVITY_FIELD_CHARS + 8),
            display_name: Some(repeated(MAX_ACTIVITY_FIELD_CHARS + 8)),
            hostname: Some(repeated(MAX_ACTIVITY_FIELD_CHARS + 8)),
            first_access: "2026-02-16T10:00:00Z".to_string(),
            last_access: repeated(MAX_ACTIVITY_FIELD_CHARS + 8),
        });

        assert_eq!(session.session_id.chars().count(), MAX_ACTIVITY_FIELD_CHARS);
        assert_eq!(
            session.summary.unwrap().chars().count(),
            MAX_ACTIVITY_DETAILS_CHARS
        );
        assert_eq!(user.username.chars().count(), MAX_ACTIVITY_FIELD_CHARS);
        assert_eq!(
            user.display_name.unwrap().chars().count(),
            MAX_ACTIVITY_FIELD_CHARS
        );
        assert!(user.last_access.ends_with(ACTIVITY_TRUNCATED_SUFFIX));
    }
}
