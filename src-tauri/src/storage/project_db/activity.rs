// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Activity log, session, and user operations.

use super::database::ProjectDatabase;
use super::types::*;
use rusqlite::{params, Result as SqlResult};

/// Preserve recorded timestamps. Compare explicit offsets by instant, without
/// assigning a timezone to legacy or local wall times.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EventTime {
    Instant(chrono::DateTime<chrono::FixedOffset>),
    Local(String),
}

impl EventTime {
    pub(super) fn parse(value: &str) -> Self {
        chrono::DateTime::parse_from_rfc3339(value)
            .map(Self::Instant)
            .unwrap_or_else(|_| Self::Local(value.to_owned()))
    }

    fn within(&self, since: Option<&Self>, until: Option<&Self>) -> bool {
        let same_kind = |x: &Self| std::mem::discriminant(self) == std::mem::discriminant(x);
        since.is_none_or(|start| same_kind(start) && self >= start)
            && until.is_none_or(|end| same_kind(end) && self <= end)
    }
}

impl ProjectDatabase {
    // ========================================================================
    // Activity Log Operations
    // ========================================================================

    /// Insert a new activity log entry
    pub fn insert_activity(&self, entry: &DbActivityEntry) -> SqlResult<()> {
        // Receipt pins are generated only by an atomic acquisition update.
        if entry.action == "acquisition_manifest" {
            return Err(rusqlite::Error::InvalidParameterName(
                "Reserved acquisition activity".into(),
            ));
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO activity_log (id, timestamp, user, category, action, description, file_path, details)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id,
                entry.timestamp,
                entry.user,
                entry.category,
                entry.action,
                entry.description,
                entry.file_path,
                entry.details,
            ],
        )?;
        Ok(())
    }

    /// Query activity log with filters
    pub fn query_activities(&self, query: &ActivityQuery) -> SqlResult<Vec<DbActivityEntry>> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let since = query.since.as_deref().map(EventTime::parse);
        let until = query.until.as_deref().map(EventTime::parse);

        // Order only keys, keeping large details out of memory until paginated.
        // SQLite date functions lose sub-millisecond precision. Both reads use
        // the same snapshot, including when an external writer is active.
        let mut stmt = tx.prepare(
            "SELECT rowid, timestamp FROM activity_log
             WHERE (?1 IS NULL OR category=?1) AND (?2 IS NULL OR user=?2)
               AND (?3 IS NULL OR file_path=?3)
               AND (?4 IS NULL OR instr(lower(description),lower(?4))>0)",
        )?;
        let mut rows = stmt.query(params![
            query.category,
            query.user,
            query.file_path,
            query.search
        ])?;
        let mut keys = Vec::new();
        while let Some(row) = rows.next()? {
            let time = EventTime::parse(&row.get::<_, String>(1)?);
            if time.within(since.as_ref(), until.as_ref()) {
                keys.push((time, row.get::<_, i64>(0)?));
            }
        }
        keys.sort_unstable_by(|(a, left), (b, right)| match (a, b) {
            (EventTime::Instant(_), EventTime::Local(_)) => std::cmp::Ordering::Less,
            (EventTime::Local(_), EventTime::Instant(_)) => std::cmp::Ordering::Greater,
            _ => b.cmp(a).then_with(|| right.cmp(left)),
        });

        let mut select = tx.prepare(
            "SELECT id, timestamp, user, category, action, description, file_path, details
             FROM activity_log WHERE rowid=?1",
        )?;
        let offset = query.offset.unwrap_or_default().max(0) as usize;
        let limit = query.limit.unwrap_or(i64::MAX).max(0) as usize;
        keys.into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, id)| {
                select.query_row([id], |row| {
                    Ok(DbActivityEntry {
                        id: row.get(0)?,
                        timestamp: row.get(1)?,
                        user: row.get(2)?,
                        category: row.get(3)?,
                        action: row.get(4)?,
                        description: row.get(5)?,
                        file_path: row.get(6)?,
                        details: row.get(7)?,
                    })
                })
            })
            .collect()
    }

    /// Get total activity count (for pagination)
    pub fn count_activities(&self, category: Option<&str>) -> SqlResult<i64> {
        let conn = self.conn.lock();
        if let Some(cat) = category {
            conn.query_row(
                "SELECT COUNT(*) FROM activity_log WHERE category = ?1",
                params![cat],
                |row| row.get(0),
            )
        } else {
            conn.query_row("SELECT COUNT(*) FROM activity_log", [], |row| row.get(0))
        }
    }

    // ========================================================================
    // Session Operations
    // ========================================================================

    /// A reused session ID must not transfer one examiner's closure to
    /// another or let an earlier snapshot erase a committed end time.
    pub fn upsert_session(&self, session: &DbProjectSession) -> SqlResult<()> {
        let conn = self.conn.lock();
        let changed = conn.execute(
            "INSERT INTO sessions (session_id, user, started_at, ended_at, duration_seconds, hostname, app_version, summary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(session_id) DO UPDATE SET
                ended_at = excluded.ended_at,
                duration_seconds = excluded.duration_seconds,
                summary = excluded.summary
             WHERE sessions.user = excluded.user
               AND sessions.started_at = excluded.started_at
               AND sessions.hostname IS excluded.hostname
               AND sessions.app_version = excluded.app_version
               AND (sessions.ended_at IS NULL OR
                   (sessions.ended_at IS excluded.ended_at
                    AND sessions.duration_seconds IS excluded.duration_seconds
                    AND sessions.summary IS excluded.summary))",
            params![
                session.session_id,
                session.user,
                session.started_at,
                session.ended_at,
                session.duration_seconds,
                session.hostname,
                session.app_version,
                session.summary,
            ],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::InvalidParameterName(
                "Session identity or recorded closure differs from the stored session".into(),
            ));
        }
        Ok(())
    }

    /// Get all sessions ordered by start time
    pub fn get_sessions(&self) -> SqlResult<Vec<DbProjectSession>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT session_id, user, started_at, ended_at, duration_seconds, hostname, app_version, summary
             FROM sessions ORDER BY started_at DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(DbProjectSession {
                session_id: row.get(0)?,
                user: row.get(1)?,
                started_at: row.get(2)?,
                ended_at: row.get(3)?,
                duration_seconds: row.get(4)?,
                hostname: row.get(5)?,
                app_version: row.get(6)?,
                summary: row.get(7)?,
            })
        })?;

        rows.collect()
    }

    /// End a session (set ended_at and duration)
    pub fn end_session(&self, session_id: &str, summary: Option<&str>) -> SqlResult<()> {
        let now = chrono::Utc::now().to_rfc3339();
        let conn = self.conn.lock();

        let started: String = conn.query_row(
            "SELECT started_at FROM sessions WHERE session_id = ?1",
            params![session_id],
            |row| row.get(0),
        )?;

        let duration = if let (Ok(start), Ok(end)) = (
            chrono::DateTime::parse_from_rfc3339(&started),
            chrono::DateTime::parse_from_rfc3339(&now),
        ) {
            Some((end - start).num_seconds())
        } else {
            None
        };

        conn.execute(
            "UPDATE sessions SET ended_at = ?1, duration_seconds = ?2, summary = COALESCE(?3, summary) WHERE session_id = ?4 AND ended_at IS NULL",
            params![now, duration, summary, session_id],
        )?;
        Ok(())
    }

    // ========================================================================
    // User Operations
    // ========================================================================

    /// Insert or update a user
    pub fn upsert_user(&self, user: &DbProjectUser) -> SqlResult<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO users (username, display_name, hostname, first_access, last_access)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(username) DO UPDATE SET
                display_name = COALESCE(excluded.display_name, users.display_name),
                hostname = COALESCE(excluded.hostname, users.hostname),
                last_access = excluded.last_access",
            params![
                user.username,
                user.display_name,
                user.hostname,
                user.first_access,
                user.last_access,
            ],
        )?;
        Ok(())
    }

    /// Get all users
    pub fn get_users(&self) -> SqlResult<Vec<DbProjectUser>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT username, display_name, hostname, first_access, last_access FROM users ORDER BY last_access DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(DbProjectUser {
                username: row.get(0)?,
                display_name: row.get(1)?,
                hostname: row.get(2)?,
                first_access: row.get(3)?,
                last_access: row.get(4)?,
            })
        })?;

        rows.collect()
    }
}
