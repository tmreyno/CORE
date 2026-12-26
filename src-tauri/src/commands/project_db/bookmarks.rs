// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for bookmarks, notes, and tags.

use super::with_project_db;
use crate::project_db::{DbAnnotationRecovery, DbBookmark, DbNote, DbTag, DbTagAssignment};
use std::collections::HashMap;

const MAX_WORKFLOW_RESPONSE_ROWS: usize = 10_000;
const MAX_WORKFLOW_FIELD_CHARS: usize = 4096;
const MAX_WORKFLOW_BODY_CHARS: usize = 16_384;
const WORKFLOW_TRUNCATED_SUFFIX: &str = "... [truncated]";

// =============================================================================
// Bookmark Commands
// =============================================================================

/// Recover only edits committed against the exact manifest being loaded.
#[tauri::command]
pub fn project_db_recover_annotations(
    window: tauri::Window,
    generation: String,
) -> Result<Option<DbAnnotationRecovery>, String> {
    with_project_db(window.label(), |db| db.recover_annotations(&generation))
}

// Display limits must never truncate the persisted evidence locator, context,
// or body. Reject an oversized write before starting its SQLite transaction.
fn check_annotation_size(value: &impl serde::Serialize) -> Result<(), String> {
    if serde_json::to_vec(value).map_err(|e| e.to_string())?.len() as u64
        > crate::project::PROJECT_FILE_READ_MAX_BYTES
    {
        return Err("Annotation exceeds the project size limit".into());
    }
    Ok(())
}

/// Insert or update a bookmark.
#[tauri::command]
pub fn project_db_upsert_bookmark(
    window: tauri::Window,
    bookmark: DbBookmark,
    generations: Option<Vec<String>>,
    labels: Option<Vec<String>>,
) -> Result<(), String> {
    check_annotation_size(&(&bookmark, &generations, &labels))?;
    if let Some(json) = &bookmark.context {
        serde_json::from_str::<HashMap<String, serde_json::Value>>(json)
            .map_err(|e| format!("Invalid bookmark context: {e}"))?;
    }
    with_project_db(window.label(), |db| match generations.as_deref() {
        Some(generation) => db.upsert_bookmark_for_snapshot(
            &bookmark,
            Some(generation),
            labels.as_deref().unwrap_or_default(),
        ),
        None => db.upsert_bookmark(&bookmark),
    })
}

/// Get all bookmarks.
#[tauri::command]
pub fn project_db_get_bookmarks(window: tauri::Window) -> Result<Vec<DbBookmark>, String> {
    with_project_db(window.label(), |db| db.get_bookmarks()).map(|bookmarks| {
        bookmarks
            .into_iter()
            .take(MAX_WORKFLOW_RESPONSE_ROWS)
            .map(bounded_bookmark)
            .collect()
    })
}

/// Delete a bookmark.
#[tauri::command]
pub fn project_db_delete_bookmark(
    window: tauri::Window,
    id: String,
    generations: Option<Vec<String>>,
) -> Result<(), String> {
    with_project_db(window.label(), |db| {
        db.delete_bookmark(&id, generations.as_deref())
    })
}

// =============================================================================
// Note Commands
// =============================================================================

/// Insert or update a note.
#[tauri::command]
pub fn project_db_upsert_note(
    window: tauri::Window,
    note: DbNote,
    generations: Option<Vec<String>>,
    labels: Option<Vec<String>>,
    context: Option<HashMap<String, serde_json::Value>>,
) -> Result<(), String> {
    check_annotation_size(&(&note, &generations, &labels, &context))?;
    with_project_db(window.label(), |db| {
        db.upsert_note(
            &note,
            generations.as_deref(),
            labels.as_deref().unwrap_or_default(),
            context.as_ref(),
        )
    })
}

/// Get all notes.
#[tauri::command]
pub fn project_db_get_notes(window: tauri::Window) -> Result<Vec<DbNote>, String> {
    with_project_db(window.label(), |db| db.get_notes()).map(|notes| {
        notes
            .into_iter()
            .take(MAX_WORKFLOW_RESPONSE_ROWS)
            .map(bounded_note)
            .collect()
    })
}

/// Delete a note.
#[tauri::command]
pub fn project_db_delete_note(
    window: tauri::Window,
    id: String,
    generations: Option<Vec<String>>,
) -> Result<(), String> {
    with_project_db(window.label(), |db| {
        db.delete_note(&id, generations.as_deref())
    })
}

// =============================================================================
// Tag Commands
// =============================================================================

/// Insert or update a tag definition.
#[tauri::command]
pub fn project_db_upsert_tag(
    window: tauri::Window,
    tag: DbTag,
    generations: Option<Vec<String>>,
) -> Result<(), String> {
    check_annotation_size(&(&tag, &generations))?;
    with_project_db(window.label(), |db| match generations.as_deref() {
        Some(generation) => db.upsert_tag_for_snapshot(&tag, Some(generation)),
        None => db.upsert_tag(&tag),
    })
}

/// Get all tags.
#[tauri::command]
pub fn project_db_get_tags(window: tauri::Window) -> Result<Vec<DbTag>, String> {
    with_project_db(window.label(), |db| db.get_tags()).map(|tags| {
        tags.into_iter()
            .take(MAX_WORKFLOW_RESPONSE_ROWS)
            .map(bounded_tag)
            .collect()
    })
}

/// Delete a tag and its assignments.
#[tauri::command]
pub fn project_db_delete_tag(
    window: tauri::Window,
    id: String,
    generations: Option<Vec<String>>,
) -> Result<(), String> {
    with_project_db(window.label(), |db| {
        db.delete_tag(&id, generations.as_deref())
    })
}

/// Assign a tag to a target.
#[tauri::command]
pub fn project_db_assign_tag(
    window: tauri::Window,
    assignment: DbTagAssignment,
) -> Result<(), String> {
    let assignment = bounded_tag_assignment(assignment);
    with_project_db(window.label(), |db| db.assign_tag(&assignment))
}

/// Remove a tag assignment.
#[tauri::command]
pub fn project_db_remove_tag(
    window: tauri::Window,
    tag_id: String,
    target_type: String,
    target_id: String,
) -> Result<(), String> {
    with_project_db(window.label(), |db| {
        db.remove_tag(&tag_id, &target_type, &target_id)
    })
}

/// Get tags for a specific target.
#[tauri::command]
pub fn project_db_get_tags_for_target(
    window: tauri::Window,
    target_type: String,
    target_id: String,
) -> Result<Vec<DbTag>, String> {
    with_project_db(window.label(), |db| {
        db.get_tags_for_target(&target_type, &target_id)
    })
    .map(|tags| {
        tags.into_iter()
            .take(MAX_WORKFLOW_RESPONSE_ROWS)
            .map(bounded_tag)
            .collect()
    })
}

fn bounded_bookmark(mut bookmark: DbBookmark) -> DbBookmark {
    bookmark.id = truncate_workflow_text(&bookmark.id, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.target_type = truncate_workflow_text(&bookmark.target_type, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.target_path = truncate_workflow_text(&bookmark.target_path, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.name = truncate_workflow_text(&bookmark.name, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.created_by = truncate_workflow_text(&bookmark.created_by, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.created_at = truncate_workflow_text(&bookmark.created_at, MAX_WORKFLOW_FIELD_CHARS);
    bookmark.color = bookmark
        .color
        .map(|value| truncate_workflow_text(&value, MAX_WORKFLOW_FIELD_CHARS));
    bookmark.notes = bookmark
        .notes
        .map(|value| truncate_workflow_text(&value, MAX_WORKFLOW_BODY_CHARS));
    bookmark.context = bookmark.context.and_then(bounded_bookmark_context);
    bookmark
}

/// Context is serialized JSON. Cutting a string mid-object loses the entry
/// address, record ID and timeline flag, even if those keys came first.
fn bounded_bookmark_context(raw: String) -> Option<String> {
    let fits = |s: &str| s.chars().nth(MAX_WORKFLOW_BODY_CHARS).is_none();
    if fits(&raw) {
        return Some(raw);
    }
    let mut value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let context = value.as_object_mut()?;
    // Keep the original representation for ordinary inputs and discard only
    // redundant fields from oversized snapshots. The project retains the
    // full context, and the bookmark also has its own notes and name.
    context.insert("contextTruncated".into(), true.into());
    if let Some(entry) = context.get_mut("entry").and_then(|v| v.as_object_mut()) {
        entry.remove("metadata");
        entry.remove("ntfs");
    }
    let compact = serde_json::to_string(context).ok()?;
    if fits(&compact) {
        return Some(compact);
    }
    if let Some(item) = context
        .get_mut("examination")
        .and_then(|v| v.as_object_mut())
    {
        item.retain(|name, _| matches!(name.as_str(), "id" | "title" | "timestamp" | "kind"));
    }
    context.retain(|name, _| {
        matches!(
            name.as_str(),
            "entry"
                | "examination"
                | "timeline"
                | "coverage"
                | "matchType"
                | "searchQuery"
                | "contextTruncated"
        )
    });
    let compact = serde_json::to_string(context).ok()?;
    if fits(&compact) {
        return Some(compact);
    }
    // Never abbreviate a source locator, record identifier or search term.
    if context.remove("searchQuery").is_some() {
        let compact = serde_json::to_string(context).ok()?;
        if fits(&compact) {
            return Some(compact);
        }
    }
    if let Some(item) = context
        .get_mut("examination")
        .and_then(|v| v.as_object_mut())
    {
        item.remove("title");
    }
    let compact = serde_json::to_string(context).ok()?;
    fits(&compact).then_some(compact)
}

fn bounded_note(mut note: DbNote) -> DbNote {
    note.id = truncate_workflow_text(&note.id, MAX_WORKFLOW_FIELD_CHARS);
    note.target_type = truncate_workflow_text(&note.target_type, MAX_WORKFLOW_FIELD_CHARS);
    note.target_path = note
        .target_path
        .map(|value| truncate_workflow_text(&value, MAX_WORKFLOW_FIELD_CHARS));
    note.title = truncate_workflow_text(&note.title, MAX_WORKFLOW_FIELD_CHARS);
    note.content = truncate_workflow_text(&note.content, MAX_WORKFLOW_BODY_CHARS);
    note.created_by = truncate_workflow_text(&note.created_by, MAX_WORKFLOW_FIELD_CHARS);
    note.created_at = truncate_workflow_text(&note.created_at, MAX_WORKFLOW_FIELD_CHARS);
    note.modified_at = truncate_workflow_text(&note.modified_at, MAX_WORKFLOW_FIELD_CHARS);
    note.priority = note
        .priority
        .map(|value| truncate_workflow_text(&value, MAX_WORKFLOW_FIELD_CHARS));
    note
}

fn bounded_tag(mut tag: DbTag) -> DbTag {
    tag.id = truncate_workflow_text(&tag.id, MAX_WORKFLOW_FIELD_CHARS);
    tag.name = truncate_workflow_text(&tag.name, MAX_WORKFLOW_FIELD_CHARS);
    tag.color = truncate_workflow_text(&tag.color, MAX_WORKFLOW_FIELD_CHARS);
    tag.description = tag
        .description
        .map(|value| truncate_workflow_text(&value, MAX_WORKFLOW_BODY_CHARS));
    tag.created_at = truncate_workflow_text(&tag.created_at, MAX_WORKFLOW_FIELD_CHARS);
    tag
}

fn bounded_tag_assignment(mut assignment: DbTagAssignment) -> DbTagAssignment {
    assignment.tag_id = truncate_workflow_text(&assignment.tag_id, MAX_WORKFLOW_FIELD_CHARS);
    assignment.target_type =
        truncate_workflow_text(&assignment.target_type, MAX_WORKFLOW_FIELD_CHARS);
    assignment.target_id = truncate_workflow_text(&assignment.target_id, MAX_WORKFLOW_FIELD_CHARS);
    assignment.assigned_at =
        truncate_workflow_text(&assignment.assigned_at, MAX_WORKFLOW_FIELD_CHARS);
    assignment.assigned_by =
        truncate_workflow_text(&assignment.assigned_by, MAX_WORKFLOW_FIELD_CHARS);
    assignment
}

fn truncate_workflow_text(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let suffix_chars = WORKFLOW_TRUNCATED_SUFFIX.chars().count();
    let keep_chars = max_chars.saturating_sub(suffix_chars);
    let end = value
        .char_indices()
        .nth(keep_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    let mut truncated = String::with_capacity(end + WORKFLOW_TRUNCATED_SUFFIX.len());
    truncated.push_str(&value[..end]);
    truncated.push_str(WORKFLOW_TRUNCATED_SUFFIX);
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_bookmark_caps_path_notes_and_context() {
        let bookmark = DbBookmark {
            id: "bm-1".to_string(),
            target_type: "hex".to_string(),
            target_path: "p".repeat(MAX_WORKFLOW_FIELD_CHARS + 32),
            name: "Magic Bytes".to_string(),
            created_by: "analyst".to_string(),
            created_at: "2026-02-16T10:00:00Z".to_string(),
            color: Some("#38bdf8".to_string()),
            notes: Some("n".repeat(MAX_WORKFLOW_BODY_CHARS + 32)),
            context: Some(serde_json::json!({
                "entry": {"dataAddr": 2048, "metadata": "c".repeat(MAX_WORKFLOW_BODY_CHARS + 32)}
            }).to_string()),
        };

        let bounded = bounded_bookmark(bookmark);

        assert_eq!(
            bounded.target_path.chars().count(),
            MAX_WORKFLOW_FIELD_CHARS
        );
        assert!(bounded.target_path.ends_with(WORKFLOW_TRUNCATED_SUFFIX));
        assert_eq!(
            bounded.notes.as_deref().unwrap().chars().count(),
            MAX_WORKFLOW_BODY_CHARS
        );
        let context = bounded.context.unwrap();
        assert!(context.chars().count() <= MAX_WORKFLOW_BODY_CHARS);
        let json: serde_json::Value = serde_json::from_str(&context).unwrap();
        assert_eq!(json["entry"]["dataAddr"], 2048);
        assert_eq!(json["contextTruncated"], true);
    }

    #[test]
    fn ordinary_bookmark_context_is_byte_identical() {
        let raw = r#"{ "searchQuery": "résumé", "custom": [1, 2], "timeline": true }"#;
        assert_eq!(bounded_bookmark_context(raw.into()).as_deref(), Some(raw));
    }

    #[test]
    fn oversized_context_retains_record_and_source_for_reopening() {
        let original = serde_json::json!({
            "entry": {
                "containerPath": "/case/image.ad1", "entryPath": "/nested/mail.ost",
                "name": "mail.ost", "size": 16818176, "isDir": false,
                "itemAddr": 1234, "dataAddr": 5678
            },
            "examination": {
                "id": "mapi-00200604", "timestamp": "2015-03-23T18:44:31.719Z",
                "title": "Réponse", "kind": "message", "description": "🌍".repeat(MAX_WORKFLOW_BODY_CHARS)
            },
            "timeline": true, "coverage": "mail", "searchQuery": "secured"
        });
        let raw = bounded_bookmark_context(original.to_string()).unwrap();
        assert!(raw.chars().count() <= MAX_WORKFLOW_BODY_CHARS);
        let saved: serde_json::Value = serde_json::from_str(&raw).unwrap();
        for key in ["entry", "timeline", "coverage", "searchQuery"] {
            assert_eq!(saved[key], original[key]);
        }
        for key in ["id", "timestamp", "kind", "title"] {
            assert_eq!(saved["examination"][key], original["examination"][key]);
        }
        assert_eq!(bounded_bookmark_context(raw.clone()), Some(raw));
    }

    #[test]
    fn oversized_search_terms_are_omitted_without_changing_locator() {
        let raw = serde_json::json!({
            "entry": {"entryPath": "Mail/Inbox"}, "examination": {"id": "mime-12", "title": "Reply"},
            "searchQuery": "x".repeat(MAX_WORKFLOW_BODY_CHARS)
        })
        .to_string();
        let result = bounded_bookmark_context(raw).unwrap();
        let value: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(value["examination"]["id"], "mime-12");
        assert_eq!(value["examination"]["title"], "Reply");
        assert!(value.get("searchQuery").is_none());
        assert!(bounded_bookmark_context("bad".repeat(MAX_WORKFLOW_BODY_CHARS)).is_none());
    }

    #[test]
    fn bounded_note_caps_target_title_and_content() {
        let note = DbNote {
            id: "note-1".to_string(),
            target_type: "source".to_string(),
            target_path: Some("t".repeat(MAX_WORKFLOW_FIELD_CHARS + 32)),
            title: "x".repeat(MAX_WORKFLOW_FIELD_CHARS + 32),
            content: "é".repeat(MAX_WORKFLOW_BODY_CHARS + 32),
            created_by: "analyst".to_string(),
            created_at: "2026-02-16T10:00:00Z".to_string(),
            modified_at: "2026-02-16T10:00:00Z".to_string(),
            priority: Some("high".to_string()),
        };

        let bounded = bounded_note(note);

        assert_eq!(
            bounded.target_path.as_deref().unwrap().chars().count(),
            MAX_WORKFLOW_FIELD_CHARS
        );
        assert_eq!(bounded.title.chars().count(), MAX_WORKFLOW_FIELD_CHARS);
        assert_eq!(bounded.content.chars().count(), MAX_WORKFLOW_BODY_CHARS);
        assert!(bounded.content.ends_with(WORKFLOW_TRUNCATED_SUFFIX));
    }

    #[test]
    fn bounded_tag_caps_description_and_assignment_fields() {
        let tag = DbTag {
            id: "tag-1".to_string(),
            name: "important".to_string(),
            color: "#ef4444".to_string(),
            description: Some("d".repeat(MAX_WORKFLOW_BODY_CHARS + 32)),
            created_at: "2026-02-16T10:00:00Z".to_string(),
        };
        let assignment = DbTagAssignment {
            tag_id: "tag-1".to_string(),
            target_type: "bookmark".to_string(),
            target_id: "t".repeat(MAX_WORKFLOW_FIELD_CHARS + 32),
            assigned_at: "2026-02-16T10:00:00Z".to_string(),
            assigned_by: "analyst".to_string(),
        };

        let bounded_tag = bounded_tag(tag);
        let bounded_assignment = bounded_tag_assignment(assignment);

        assert_eq!(
            bounded_tag.description.as_deref().unwrap().chars().count(),
            MAX_WORKFLOW_BODY_CHARS
        );
        assert_eq!(
            bounded_assignment.target_id.chars().count(),
            MAX_WORKFLOW_FIELD_CHARS
        );
    }

    #[test]
    fn truncate_workflow_text_allows_exact_limit() {
        let value = "x".repeat(MAX_WORKFLOW_FIELD_CHARS);

        assert_eq!(
            truncate_workflow_text(&value, MAX_WORKFLOW_FIELD_CHARS),
            value
        );
    }
}
