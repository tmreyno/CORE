// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for export history, COC items
//! (immutability model), amendments, audit log, and COC transfers.

use super::{with_project_db, with_report_db, ReportProjectScope};
use crate::project_db::{
    DbCocAmendment, DbCocAuditEntry, DbCocItem, DbCocSnapshot, DbCocTransfer, DbExportRecord,
};

const MAX_FORENSIC_RESPONSE_ROWS: usize = 10_000;
const MAX_FORENSIC_FIELD_CHARS: usize = 4096;
const MAX_FORENSIC_TEXT_CHARS: usize = 65_536;
const MAX_FORENSIC_JSON_CHARS: usize = 65_536;
// =============================================================================
// Export History Commands
// =============================================================================

/// Insert an export record.
#[tauri::command]
pub fn project_db_insert_export(
    window: tauri::Window,
    record: DbExportRecord,
) -> Result<(), String> {
    validate_export_record(&record)?;
    with_project_db(window.label(), |db| db.insert_export(&record))
}

/// Update an export record (status, completed_at, error, etc.).
#[tauri::command]
pub fn project_db_update_export(
    window: tauri::Window,
    record: DbExportRecord,
) -> Result<(), String> {
    validate_export_record(&record)?;
    with_project_db(window.label(), |db| db.update_export(&record))
}

/// Get export records, most recent first.
#[tauri::command]
pub fn project_db_get_exports(
    window: tauri::Window,
    limit: Option<i64>,
) -> Result<Vec<DbExportRecord>, String> {
    let limit = limit
        .unwrap_or(MAX_FORENSIC_RESPONSE_ROWS as i64)
        .clamp(0, MAX_FORENSIC_RESPONSE_ROWS as i64);
    let rows = with_project_db(window.label(), |db| db.get_exports(Some(limit)))?;
    complete_rows(rows, validate_export_record)
}

/// Delete an export record.
#[tauri::command]
pub fn project_db_delete_export(window: tauri::Window, id: String) -> Result<(), String> {
    check_text(&id, MAX_FORENSIC_FIELD_CHARS)?;
    with_project_db(window.label(), |db| db.delete_export(&id))
}

// =============================================================================
// COC Item Commands (v5 — immutability model)
// =============================================================================

/// Insert a new COC item (draft status). Fails if ID already exists.
#[tauri::command]
pub fn project_db_insert_coc_item(window: tauri::Window, record: DbCocItem) -> Result<(), String> {
    validate_coc_item(&record)?;
    with_project_db(window.label(), |db| db.insert_coc_item(&record))
}

/// Insert or update a COC item (allowed ONLY for draft items).
#[tauri::command]
pub fn project_db_upsert_coc_item(window: tauri::Window, record: DbCocItem) -> Result<(), String> {
    validate_coc_item(&record)?;
    with_project_db(window.label(), |db| db.upsert_coc_item(&record))
}

/// Persist the complete transfer list for each supplied wizard item in one transaction.
#[tauri::command]
pub fn project_db_sync_coc_items(
    window: tauri::Window,
    items: Vec<DbCocSnapshot>,
    performed_by: Option<String>,
    report_scope: Option<ReportProjectScope>,
) -> Result<(), String> {
    check_text(
        performed_by.as_deref().unwrap_or_default(),
        MAX_FORENSIC_FIELD_CHARS,
    )?;
    check_row_count(items.len())?;
    let mut transfers = 0usize;
    for snapshot in &items {
        validate_coc_item(&snapshot.item)?;
        transfers = transfers.saturating_add(snapshot.transfers.len());
        check_row_count(transfers)?;
        snapshot
            .transfers
            .iter()
            .try_for_each(validate_coc_transfer)?;
    }
    with_report_db(window.label(), report_scope, |db| {
        db.sync_coc_items(&items, performed_by.as_deref())
    })
}

/// Get COC items, optionally filtered by case number.
#[tauri::command]
pub fn project_db_get_coc_items(
    window: tauri::Window,
    case_number: Option<String>,
    report_scope: Option<ReportProjectScope>,
) -> Result<Vec<DbCocItem>, String> {
    check_text(
        case_number.as_deref().unwrap_or_default(),
        MAX_FORENSIC_FIELD_CHARS,
    )?;
    let rows = with_report_db(window.label(), report_scope, |db| {
        db.get_coc_items(case_number.as_deref())
    })?;
    complete_rows(rows, validate_coc_item)
}

/// Lock a COC item — makes it immutable (only amendments allowed after this).
#[tauri::command]
pub fn project_db_lock_coc_item(
    window: tauri::Window,
    id: String,
    locked_by: String,
    report_scope: Option<ReportProjectScope>,
) -> Result<String, String> {
    check_text(&id, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(&locked_by, MAX_FORENSIC_FIELD_CHARS)?;
    with_report_db(window.label(), report_scope, |db| {
        db.lock_coc_item(&id, &locked_by)
    })
}

/// Amend a field on a COC item (requires initials + date). Creates amendment record.
#[allow(
    clippy::too_many_arguments,
    reason = "Tauri binds the existing custody amendment keys separately"
)]
#[tauri::command]
pub fn project_db_amend_coc_item(
    window: tauri::Window,
    coc_item_id: String,
    field_name: String,
    old_value: String,
    new_value: String,
    amended_by_initials: String,
    reason: Option<String>,
    report_scope: Option<ReportProjectScope>,
) -> Result<DbCocAmendment, String> {
    check_text(&coc_item_id, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(&field_name, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(&old_value, MAX_FORENSIC_TEXT_CHARS)?;
    let limit = match field_name.as_str() {
        "description"
        | "owner_address"
        | "collection_method_other"
        | "storage_location_detail"
        | "reason_submitted"
        | "intake_hashes_json"
        | "notes"
        | "disposition_notes" => MAX_FORENSIC_TEXT_CHARS,
        _ => MAX_FORENSIC_FIELD_CHARS,
    };
    check_text(&new_value, limit)?;
    check_text(&amended_by_initials, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(
        reason.as_deref().unwrap_or_default(),
        MAX_FORENSIC_TEXT_CHARS,
    )?;
    with_report_db(window.label(), report_scope, |db| {
        db.amend_coc_item(
            &coc_item_id,
            &field_name,
            &old_value,
            &new_value,
            &amended_by_initials,
            reason.as_deref(),
        )
    })
}

/// Soft-delete (void) a COC item. Record remains for audit trail.
#[tauri::command]
pub fn project_db_delete_coc_item(
    window: tauri::Window,
    id: String,
    voided_by: String,
    reason: String,
    report_scope: Option<ReportProjectScope>,
) -> Result<(), String> {
    check_text(&id, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(&voided_by, MAX_FORENSIC_FIELD_CHARS)?;
    check_text(&reason, MAX_FORENSIC_TEXT_CHARS)?;
    with_report_db(window.label(), report_scope, |db| {
        db.delete_coc_item(&id, &voided_by, &reason)
    })
}

/// Get amendments for a COC item.
#[tauri::command]
pub fn project_db_get_coc_amendments(
    window: tauri::Window,
    coc_item_id: String,
) -> Result<Vec<DbCocAmendment>, String> {
    check_text(&coc_item_id, MAX_FORENSIC_FIELD_CHARS)?;
    let rows = with_project_db(window.label(), |db| db.get_coc_amendments(&coc_item_id))?;
    complete_rows(rows, validate_coc_amendment)
}

/// Return complete audit records for one custody item or the whole project.
#[tauri::command]
pub fn project_db_get_coc_audit_log(
    window: tauri::Window,
    coc_item_id: Option<String>,
) -> Result<Vec<DbCocAuditEntry>, String> {
    check_text(
        coc_item_id.as_deref().unwrap_or_default(),
        MAX_FORENSIC_FIELD_CHARS,
    )?;
    let rows = with_project_db(window.label(), |db| {
        db.get_coc_audit_log(coc_item_id.as_deref())
    })?;
    complete_rows(rows, validate_coc_audit_entry)
}

/// Insert a COC audit log entry.
#[tauri::command]
pub fn project_db_insert_coc_audit_entry(
    window: tauri::Window,
    entry: DbCocAuditEntry,
) -> Result<(), String> {
    validate_coc_audit_entry(&entry)?;
    with_project_db(window.label(), |db| db.insert_coc_audit_entry(&entry))
}

// =============================================================================
// COC Transfer Commands
// =============================================================================

/// Insert or update a COC transfer record.
#[tauri::command]
pub fn project_db_upsert_coc_transfer(
    window: tauri::Window,
    record: DbCocTransfer,
) -> Result<(), String> {
    validate_coc_transfer(&record)?;
    with_project_db(window.label(), |db| db.upsert_coc_transfer(&record))
}

/// Get transfers for a specific COC item.
#[tauri::command]
pub fn project_db_get_coc_transfers(
    window: tauri::Window,
    coc_item_id: String,
) -> Result<Vec<DbCocTransfer>, String> {
    check_text(&coc_item_id, MAX_FORENSIC_FIELD_CHARS)?;
    let rows = with_project_db(window.label(), |db| db.get_coc_transfers(&coc_item_id))?;
    complete_rows(rows, validate_coc_transfer)
}

/// Get all COC transfers.
#[tauri::command]
pub fn project_db_get_all_coc_transfers(
    window: tauri::Window,
    report_scope: Option<ReportProjectScope>,
) -> Result<Vec<DbCocTransfer>, String> {
    let rows = with_report_db(window.label(), report_scope, |db| {
        db.get_all_coc_transfers()
    })?;
    complete_rows(rows, validate_coc_transfer)
}

/// Delete a COC transfer.
#[tauri::command]
pub fn project_db_delete_coc_transfer(window: tauri::Window, id: String) -> Result<(), String> {
    check_text(&id, MAX_FORENSIC_FIELD_CHARS)?;
    with_project_db(window.label(), |db| db.delete_coc_transfer(&id))
}

// Never clip a custody ID, fact, or JSON document to fit the transport.
// A partial history must not be interpreted as a complete snapshot on save.
fn check_text(value: &str, limit: usize) -> Result<(), String> {
    if value.chars().nth(limit).is_some() {
        return Err(format!(
            "Forensic record field exceeds the {limit} character limit"
        ));
    }
    Ok(())
}

fn check_row_count(count: usize) -> Result<(), String> {
    if count > MAX_FORENSIC_RESPONSE_ROWS {
        return Err(format!(
            "Forensic history exceeds {MAX_FORENSIC_RESPONSE_ROWS} rows. Narrow the query."
        ));
    }
    Ok(())
}

fn complete_rows<T>(
    rows: Vec<T>,
    validate: fn(&T) -> Result<(), String>,
) -> Result<Vec<T>, String> {
    check_row_count(rows.len())?;
    rows.iter().try_for_each(validate)?;
    Ok(rows)
}

fn check_fields(limit: usize, values: &[Option<&str>]) -> Result<(), String> {
    for value in values.iter().flatten() {
        check_text(value, limit)?;
    }
    Ok(())
}

pub(super) fn validate_export_record(record: &DbExportRecord) -> Result<(), String> {
    check_fields(
        MAX_FORENSIC_FIELD_CHARS,
        &[
            Some(&record.id),
            Some(&record.export_type),
            Some(&record.started_at),
            record.completed_at.as_deref(),
            Some(&record.initiated_by),
            Some(&record.status),
            record.archive_name.as_deref(),
            record.archive_format.as_deref(),
            record.compression_level.as_deref(),
            record.manifest_hash.as_deref(),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_JSON_CHARS,
        &[
            Some(&record.source_paths_json),
            record.options_json.as_deref(),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_TEXT_CHARS,
        &[Some(&record.destination), record.error.as_deref()],
    )?;
    Ok(())
}

pub(super) fn validate_coc_item(item: &DbCocItem) -> Result<(), String> {
    check_fields(
        MAX_FORENSIC_FIELD_CHARS,
        &[
            Some(&item.id),
            Some(&item.coc_number),
            item.evidence_file_id.as_deref(),
            Some(&item.case_number),
            Some(&item.evidence_id),
            Some(&item.item_type),
            item.case_title.as_deref(),
            item.office.as_deref(),
            item.owner_name.as_deref(),
            item.owner_phone.as_deref(),
            item.source.as_deref(),
            item.other_contact_name.as_deref(),
            item.other_contact_relation.as_deref(),
            item.other_contact_phone.as_deref(),
            item.collection_method.as_deref(),
            item.make.as_deref(),
            item.model.as_deref(),
            item.serial_number.as_deref(),
            item.capacity.as_deref(),
            Some(&item.condition),
            Some(&item.acquisition_date),
            Some(&item.entered_custody_date),
            Some(&item.submitted_by),
            item.collected_date.as_deref(),
            Some(&item.received_by),
            item.received_location.as_deref(),
            item.storage_location.as_deref(),
            item.storage_class.as_deref(),
            item.disposition.as_deref(),
            item.disposition_by.as_deref(),
            item.returned_to.as_deref(),
            item.destruction_date.as_deref(),
            item.disposition_date.as_deref(),
            Some(&item.created_at),
            Some(&item.modified_at),
            Some(&item.status),
            item.locked_at.as_deref(),
            item.locked_by.as_deref(),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_TEXT_CHARS,
        &[
            Some(&item.description),
            item.owner_address.as_deref(),
            item.collection_method_other.as_deref(),
            item.storage_location_detail.as_deref(),
            item.reason_submitted.as_deref(),
            item.notes.as_deref(),
            item.disposition_notes.as_deref(),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_JSON_CHARS,
        &[item.intake_hashes_json.as_deref()],
    )?;
    Ok(())
}

pub(super) fn validate_coc_amendment(amendment: &DbCocAmendment) -> Result<(), String> {
    check_fields(
        MAX_FORENSIC_FIELD_CHARS,
        &[
            Some(&amendment.id),
            Some(&amendment.coc_item_id),
            Some(&amendment.field_name),
            Some(&amendment.amended_by_initials),
            Some(&amendment.amended_at),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_TEXT_CHARS,
        &[
            Some(&amendment.old_value),
            Some(&amendment.new_value),
            amendment.reason.as_deref(),
        ],
    )?;
    Ok(())
}

pub(super) fn validate_coc_audit_entry(entry: &DbCocAuditEntry) -> Result<(), String> {
    check_fields(
        MAX_FORENSIC_FIELD_CHARS,
        &[
            Some(&entry.id),
            entry.coc_item_id.as_deref(),
            Some(&entry.action),
            Some(&entry.performed_by),
            Some(&entry.performed_at),
        ],
    )?;
    check_fields(
        crate::project_db::MAX_COC_AUDIT_CHARS,
        &[Some(&entry.summary), entry.details_json.as_deref()],
    )?;
    Ok(())
}

pub(super) fn validate_coc_transfer(transfer: &DbCocTransfer) -> Result<(), String> {
    check_fields(
        MAX_FORENSIC_FIELD_CHARS,
        &[
            Some(&transfer.id),
            Some(&transfer.coc_item_id),
            Some(&transfer.timestamp),
            Some(&transfer.released_by),
            Some(&transfer.received_by),
            transfer.location.as_deref(),
            transfer.storage_location.as_deref(),
            transfer.storage_class.as_deref(),
            transfer.storage_date.as_deref(),
            transfer.method.as_deref(),
        ],
    )?;
    check_fields(
        MAX_FORENSIC_TEXT_CHARS,
        &[
            Some(&transfer.purpose),
            transfer.storage_location_detail.as_deref(),
            transfer.notes.as_deref(),
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repeated(len: usize) -> String {
        "x".repeat(len)
    }

    #[test]
    fn export_record_keeps_all_source_paths_and_nested_receipts_or_fails() {
        let paths = serde_json::to_string(&vec!["source"; 300]).unwrap();
        let mut record: DbExportRecord = serde_json::from_value(serde_json::json!({
            "id":"export-1","exportType":"e01","destination":"/output","sourcePathsJson":paths,
            "startedAt":"2026-02-16T10:00:00Z","initiatedBy":"examiner","status":"in_progress",
            "totalFiles":300,"totalBytes":0,
            "optionsJson":r#"{ "details": {"a":{"b":{"c":{"receipt":"exact"}}}} }"#
        }))
        .unwrap();
        let rows = complete_rows(vec![record.clone()], validate_export_record).unwrap();
        assert_eq!(rows[0], record);
        record.source_paths_json = repeated(MAX_FORENSIC_JSON_CHARS + 1);
        assert!(validate_export_record(&record).is_err());
    }

    #[test]
    fn custody_history_is_exact_or_fails_explicitly() {
        let entry = DbCocAuditEntry {
            id: "audit-1".to_string(),
            coc_item_id: Some("item-1".to_string()),
            action: "amended".to_string(),
            performed_by: "examiner".to_string(),
            performed_at: "2026-02-16T10:00:00Z".to_string(),
            summary: "Original facts".to_string(),
            details_json: Some(format!(
                r#"{{ "before": {{ "a": {{ "b": {{ "c": "{}" }} }} }} }}"#,
                repeated(MAX_FORENSIC_FIELD_CHARS + 1)
            )),
        };
        let rows = complete_rows(vec![entry.clone()], validate_coc_audit_entry).unwrap();
        assert_eq!(rows[0], entry);
        let mut too_long = entry;
        too_long.details_json = Some(repeated(MAX_FORENSIC_JSON_CHARS + 1));
        assert!(complete_rows(vec![too_long], validate_coc_audit_entry).is_err());
        assert!(check_text(
            &"é".repeat(MAX_FORENSIC_FIELD_CHARS + 1),
            MAX_FORENSIC_FIELD_CHARS
        )
        .is_err());
        assert!(complete_rows(vec![(); MAX_FORENSIC_RESPONSE_ROWS + 1], |_| Ok(())).is_err());
    }
}
