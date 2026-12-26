// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Custody and activity integrity tests use synthetic cases in disposable databases.

use super::*;

fn draft() -> DbCocSnapshot {
    let entry = make_import_package().coc_items.pop().unwrap();
    let mut item = entry.item;
    item.status = "draft".into();
    item.locked_at = None;
    item.locked_by = None;
    item.evidence_file_id = None;
    item.case_number = "CASE-11".into();
    DbCocSnapshot {
        item,
        transfers: entry.transfers,
    }
}

fn save(db: &ProjectDatabase, snapshot: &DbCocSnapshot) -> rusqlite::Result<()> {
    db.sync_coc_items(std::slice::from_ref(snapshot), Some("Auditor"))
}

fn details(entry: &DbCocAuditEntry) -> serde_json::Value {
    serde_json::from_str(entry.details_json.as_ref().unwrap()).unwrap()
}

#[test]
fn custody_reopen_keeps_storage_transfer_and_actor_and_replay_is_idempotent() {
    let (dir, db) = create_test_db();
    let mut snapshot = draft();
    snapshot.item.intake_hashes_json = Some(" [ ] ".into());
    save(&db, &snapshot).unwrap();
    drop(db);

    let db = ProjectDatabase::open(&dir.path().join("test.ffxdb")).unwrap();
    assert_eq!(
        db.get_coc_items(Some("CASE-11")).unwrap(),
        vec![snapshot.item.clone()]
    );
    assert_eq!(
        db.get_coc_transfers(&snapshot.item.id).unwrap(),
        snapshot.transfers
    );
    let audit = db.get_coc_audit_log(Some(&snapshot.item.id)).unwrap();
    assert_eq!(audit.len(), 2);
    assert!(audit.iter().all(|entry| entry.performed_by == "Auditor"));
    assert_eq!(
        details(&audit[0])["after"]["storageLocationDetail"],
        "Shelf 7"
    );
    assert_eq!(details(&audit[1])["after"]["id"], snapshot.transfers[0].id);

    snapshot.item.modified_at = "2026-05-01".into();
    snapshot.item.intake_hashes_json = None;
    save(&db, &snapshot).unwrap();
    assert_eq!(db.get_coc_audit_log(None).unwrap(), audit);

    snapshot.item.storage_location_detail = Some("Bin 8".into());
    snapshot.transfers[0].received_by = "B".into();
    save(&db, &snapshot).unwrap();
    snapshot.transfers.clear();
    save(&db, &snapshot).unwrap();
    assert!(db.get_all_coc_transfers().unwrap().is_empty());
    let audit = db.get_coc_audit_log(None).unwrap();
    assert_eq!(audit.len(), 5);
    assert_eq!(
        details(&audit[2])["before"]["storageLocationDetail"],
        "Shelf 7"
    );
    assert_eq!(
        details(&audit[2])["after"]["storageLocationDetail"],
        "Bin 8"
    );
    assert_eq!(audit[3].action, "transfer_updated");
    assert_eq!(audit[4].action, "transfer_removed");
    assert_eq!(details(&audit[4])["before"]["receivedBy"], "B");
}

#[test]
fn custody_batch_rejects_reattribution_duplicates_dangling_evidence_and_partial_changes() {
    let (_dir, db) = create_test_db();
    let mut original = draft();
    save(&db, &original).unwrap();
    let before = db.get_coc_audit_log(None).unwrap();
    let mut other = original.clone();
    other.item.id = "other".into();
    other.item.coc_number = "COC-002".into();
    assert!(save(&db, &other).is_err()); // child refers to a different parent
    other.transfers[0].coc_item_id = other.item.id.clone();
    assert!(db.upsert_coc_transfer(&other.transfers[0]).is_err());
    original.transfers.clear();
    original.item.notes = None;
    assert!(db
        .sync_coc_items(&[original.clone(), other.clone()], None)
        .is_err());
    assert!(db
        .sync_coc_items(&[original.clone(), original], None)
        .is_err());
    other.transfers[0].id = "new transfer".into();
    other.transfers.push(other.transfers[0].clone());
    assert!(save(&db, &other).is_err());
    other.transfers.clear();
    other.item.evidence_file_id = Some("nonexistent".into());
    assert!(save(&db, &other).is_err());
    assert_eq!(db.get_coc_items(None).unwrap(), vec![draft().item]);
    assert_eq!(db.get_all_coc_transfers().unwrap(), draft().transfers);
    assert_eq!(db.get_coc_audit_log(None).unwrap(), before);
}

#[test]
fn unusable_transfer_times_cannot_become_immutable() {
    let (_dir, db) = create_test_db();
    let mut snapshot = draft();
    let id = &snapshot.item.id;
    for time in ["2026-04-14T10:06:00", "2026-02-30T10:06:00Z"] {
        snapshot.transfers[0].timestamp = time.into();
        save(&db, &snapshot).unwrap();
        assert!(db.lock_coc_item(id, "Examiner").is_err());
    }
    snapshot.transfers[0].timestamp = "2026-04-14T10:06:00Z".into();
    save(&db, &snapshot).unwrap();
    db.lock_coc_item(id, "Examiner").unwrap();
    let mut invalid = snapshot.transfers[0].clone();
    invalid.id = "invalid-append".into();
    invalid.timestamp = "yesterday".into();
    assert!(db.upsert_coc_transfer(&invalid).is_err());
    assert_eq!(db.get_coc_transfers(id).unwrap(), snapshot.transfers);
}

#[test]
fn custody_lock_stale_amendment_append_only_and_void() {
    let (_dir, db) = create_test_db();
    let mut snapshot = draft();
    let id = snapshot.item.id.clone();
    let mut forged = snapshot.item.clone();
    forged.status = "locked".into();
    assert!(db.insert_coc_item(&forged).is_err());
    snapshot.transfers[0].timestamp.clear();
    save(&db, &snapshot).unwrap();
    assert!(db.lock_coc_item(&id, "AB").is_err());
    snapshot.transfers[0].timestamp = "2026-04-14T02:06:00-08:00".into();
    save(&db, &snapshot).unwrap();
    let amend = |old: &str, actor: &str| {
        db.amend_coc_item(&id, "notes", old, "Corrected", actor, Some("reason"))
    };
    assert!(amend("Imported note", "AB").is_err());
    assert!(db.lock_coc_item(&id, " ").is_err());
    let time = db.lock_coc_item(&id, "AB").unwrap();
    assert!(db.upsert_coc_item(&snapshot.item).is_err());
    assert!(db.delete_coc_transfer(&snapshot.transfers[0].id).is_err());
    assert!(amend("stale", "AB").is_err());
    assert!(amend("Imported note", " ").is_err());
    assert!(db.get_coc_amendments(&id).unwrap().is_empty());
    let amendment = amend("Imported note", "CD").unwrap();
    assert_eq!(db.get_coc_amendments(&id).unwrap(), vec![amendment.clone()]);
    let audit = db.get_coc_audit_log(Some(&id)).unwrap();
    let event = audit
        .iter()
        .find(|entry| entry.action == "amended")
        .unwrap();
    assert_eq!(details(event)["amendmentId"], amendment.id);
    assert_eq!(details(event)["old_value"], "Imported note");
    let mut caller_event = event.clone();
    caller_event.id = "bogus".into();
    assert!(db.insert_coc_audit_entry(&caller_event).is_err());
    snapshot.item = db.get_coc_items(None).unwrap().pop().unwrap();
    assert_eq!(snapshot.item.locked_at.as_deref(), Some(time.as_str()));
    assert_eq!(snapshot.item.notes.as_deref(), Some("Corrected"));
    let mut append = snapshot.transfers[0].clone();
    append.timestamp = "2026-04-14T10:05:00Z".into();
    append.id = "earlier".into();
    snapshot.transfers.push(append.clone());
    save(&db, &snapshot).unwrap();
    assert_eq!(db.get_coc_transfers(&id).unwrap()[0], append);
    snapshot.transfers.pop();
    assert!(save(&db, &snapshot).is_err());
    append.received_by = "someone else".into();
    assert!(db.upsert_coc_transfer(&append).is_err());
    assert!(db.delete_coc_item(&id, "", "void").is_err());
    db.delete_coc_item(&id, "AB", "duplicate").unwrap();
    assert!(db.delete_coc_item(&id, "CD", "repeat").is_err());
    append.id = "after-void".into();
    assert!(db.upsert_coc_transfer(&append).is_err());
    assert!(amend("Corrected", "AB").is_err());
    assert!(db.get_coc_items(None).unwrap().is_empty());
    assert_eq!(db.get_coc_transfers(&id).unwrap().len(), 2);
    let history = db.get_coc_audit_log(Some(&id)).unwrap();
    let last = history.last().unwrap();
    assert_eq!(last.action, "voided");
    assert_eq!(details(last)["reason"], "duplicate");
}

#[test]
fn audit_write_failures_roll_back_mutations_and_amendments() {
    let (_dir, db) = create_test_db();
    let mut snapshot = draft();
    let id = snapshot.item.id.clone();
    let fail = || {
        db.conn
            .lock()
            .execute_batch(
                "CREATE TRIGGER reject_audit BEFORE INSERT ON coc_audit_log
         BEGIN SELECT RAISE(ABORT,'simulated audit write failure'); END;",
            )
            .unwrap()
    };
    let permit = || {
        db.conn
            .lock()
            .execute_batch("DROP TRIGGER reject_audit")
            .unwrap()
    };
    fail();
    assert!(save(&db, &snapshot).is_err());
    assert!(db.get_coc_items(None).unwrap().is_empty());
    permit();
    save(&db, &snapshot).unwrap();
    fail();
    snapshot.item.notes = None;
    assert!(save(&db, &snapshot).is_err());
    assert!(db.delete_coc_transfer(&snapshot.transfers[0].id).is_err());
    assert!(db.lock_coc_item(&id, "AB").is_err());
    assert!(db.delete_coc_item(&id, "AB", "void").is_err());
    assert_eq!(db.get_coc_items(None).unwrap(), vec![draft().item]);
    assert_eq!(db.get_all_coc_transfers().unwrap(), snapshot.transfers);
    permit();
    db.lock_coc_item(&id, "AB").unwrap();
    fail();
    assert!(db
        .amend_coc_item(&id, "notes", "Imported note", "different", "AB", None)
        .is_err());
    assert!(db.get_coc_amendments(&id).unwrap().is_empty());
    assert_eq!(db.get_coc_items(None).unwrap()[0].notes, draft().item.notes);
    assert_eq!(db.get_coc_audit_log(None).unwrap().len(), 3);
}

#[test]
fn package_links_fail_closed_and_import_never_invents_history() {
    let (_dir, db) = create_test_db();
    let mut package = make_import_package();
    package.coc_items[0].transfers[0].coc_item_id = "elsewhere".into();
    assert!(db.import_evidence_collection_package(&package).is_err());
    assert!(db.get_coc_items(None).unwrap().is_empty());
    let entry = &mut package.coc_items[0];
    entry.transfers[0].coc_item_id = entry.item.id.clone();
    entry.transfers[0].timestamp.clear();
    entry.transfers[0].received_by.clear();
    entry.transfers[0].released_by.clear();
    entry.item.submitted_by.clear();
    entry.item.received_by.clear();
    entry.item.acquisition_date.clear();
    entry.item.entered_custody_date.clear();
    entry.amendments[0].old_value = " original ".into();
    entry.amendments[0].amended_at.clear();
    entry.amendments[0].amended_by_initials.clear();
    entry.audit_log.push(DbCocAuditEntry {
        id: "source-audit".into(),
        coc_item_id: Some(entry.item.id.clone()),
        action: "source-event".into(),
        performed_by: "historical".into(),
        performed_at: "2026-01-01T01:00:00Z".into(),
        summary: "Original event".into(),
        details_json: None,
    });
    db.import_evidence_collection_package(&package).unwrap();
    let item = db.get_coc_items(None).unwrap().pop().unwrap();
    assert!(item.acquisition_date.is_empty() && item.entered_custody_date.is_empty());
    assert!(item.submitted_by.is_empty() && item.received_by.is_empty());
    let transfer = db.get_coc_transfers(&item.id).unwrap().pop().unwrap();
    assert!(
        transfer.timestamp.is_empty()
            && transfer.received_by.is_empty()
            && transfer.released_by.is_empty()
    );
    let amended = db.get_coc_amendments(&item.id).unwrap().pop().unwrap();
    assert_eq!(amended.old_value, " original ");
    assert!(amended.amended_at.is_empty() && amended.amended_by_initials.is_empty());
    let audit = db.get_coc_audit_log(Some(&item.id)).unwrap();
    assert_eq!(audit.len(), 2);
    let imported = audit.iter().find(|x| x.action == "imported").unwrap();
    assert_eq!(imported.performed_by, "CORE");
    assert_eq!(
        details(imported)["transferIds"]["transfer-src-1"],
        transfer.id
    );
    assert_eq!(
        details(imported)["auditIds"]["source-audit"],
        audit
            .iter()
            .find(|x| x.action == "source-event")
            .unwrap()
            .id
    );
}

#[test]
fn activity_file_filter_literal_search_offset_and_timestamp_precision() {
    let (_dir, db) = create_test_db();
    let mut entry = DbActivityEntry {
        id: "a".into(),
        timestamp: "2026-04-14T00:00:00.1234Z".into(),
        user: "examiner".into(),
        category: "review".into(),
        action: "read".into(),
        description: "Examined 9%_".into(),
        file_path: Some("case/A/item.E01".into()),
        details: None,
    };
    db.insert_activity(&entry).unwrap();
    entry.id = "b".into();
    entry.timestamp = "2026-04-13T15:00:00.1235-09:00".into();
    db.insert_activity(&entry).unwrap();
    entry.id = "c".into();
    db.insert_activity(&entry).unwrap();
    entry.id = "d".into();
    entry.file_path = Some("case/B/item.E01".into());
    db.insert_activity(&entry).unwrap();
    entry.id = "e".into();
    entry.file_path = Some("case/A/item.E01".into());
    entry.description = "Examined 900".into();
    db.insert_activity(&entry).unwrap();
    let mut query = ActivityQuery {
        file_path: entry.file_path,
        search: Some("%_".into()),
        ..Default::default()
    };
    let ids = |q: &ActivityQuery| {
        db.query_activities(q)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&query), ["c", "b", "a"]);
    query.offset = Some(1);
    assert_eq!(ids(&query), ["b", "a"]);
    query.since = Some("2026-04-14T00:00:00.1235Z".into());
    assert_eq!(ids(&query), ["b"]);
    query.until = Some("2026-04-14T00:00:00.1235Z".into());
    assert_eq!(ids(&query), ["b"]);
}

#[test]
fn manifest_receipts_require_matching_job_origin_and_cannot_replace_history() {
    let (dir, db) = create_test_db();
    let mut record: DbExportRecord = serde_json::from_value(serde_json::json!({
        "id":"job","exportType":"e01","destination":"base","sourcePathsJson":"[\"device\"]",
        "startedAt":"2026-02-16T10:00:00Z","initiatedBy":"examiner","status":"in_progress",
        "totalFiles":1,"totalBytes":0,"encrypted":false,
    }))
    .unwrap();
    db.insert_export(&record).unwrap();
    record.status = "completed".into();
    assert!(db.update_export(&record).is_err());
    let path = "base.core-manifest.json";
    let digest = "a".repeat(64);
    record.manifest_hash = Some(digest.clone());
    let options = |name: &str, hash: &str| {
        Some(serde_json::json!({"manifest":{"path":name,"sha256":hash}}).to_string())
    };
    record.options_json = options("wrong", &digest);
    assert!(db.update_export(&record).is_err());
    record.options_json = options(path, &digest);
    let mut bogus = record.clone();
    bogus.initiated_by = "different".into();
    assert!(db.update_export(&bogus).is_err());
    bogus = record.clone();
    bogus.source_paths_json = "[]".into();
    assert!(db.update_export(&bogus).is_err());
    assert_eq!(db.get_exports(None).unwrap()[0].status, "in_progress");
    db.update_export(&record).unwrap();
    db.update_export(&record).unwrap();
    let mut events = db.query_activities(&ActivityQuery::default()).unwrap();
    assert_eq!(events.len(), 1);
    let mut fake = events.pop().unwrap();
    assert_eq!(fake.user, "examiner");
    fake.id = "forged".into();
    assert!(db.insert_activity(&fake).is_err());
    let other = "b".repeat(64);
    record.options_json = options(path, &other);
    record.manifest_hash = Some(other.clone());
    assert!(db.update_export(&record).is_err());
    assert_eq!(
        db.get_exports(None).unwrap()[0].manifest_hash.as_deref(),
        Some(digest.as_str())
    );
    db.delete_export(&record.id).unwrap();
    drop(db);
    let db = ProjectDatabase::open(&dir.path().join("test.ffxdb")).unwrap();
    assert_eq!(db.manifest_pins().unwrap()[path], digest);
    db.conn.lock().execute(
        "INSERT INTO activity_log SELECT 'duplicate', timestamp,user,category,action,description,file_path,?1 FROM activity_log LIMIT 1",
        [serde_json::json!({"path":path,"sha256":other}).to_string()]
    ).unwrap();
    assert!(db.manifest_pins().is_err());
}
