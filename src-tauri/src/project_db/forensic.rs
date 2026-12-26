// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Forensic workflow operations: exports, chain of custody, COC items
//! (immutability model), amendments, audit log, and transfers.

use super::activity::EventTime;
use super::database::ProjectDatabase;
use super::types::*;
use rusqlite::{params, Connection, OptionalExtension, Result as SqlResult};
use std::collections::HashSet;

fn invalid_custody(reason: &str) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(
        std::io::Error::new(std::io::ErrorKind::InvalidInput, reason.to_owned()).into(),
    )
}

fn require_text(value: &str, reason: &str) -> SqlResult<()> {
    if value.trim().is_empty() {
        return Err(invalid_custody(reason));
    }
    Ok(())
}

fn intake(value: Option<&str>) -> SqlResult<serde_json::Value> {
    match value {
        None => Ok(serde_json::json!([])),
        Some(v) => serde_json::from_str::<serde_json::Value>(v)
            .ok()
            .filter(|x| x.is_array())
            .ok_or_else(|| invalid_custody("Expected an array of intake hashes")),
    }
}

fn validate_transfer_parties(transfer: &DbCocTransfer) -> SqlResult<()> {
    chrono::DateTime::parse_from_rfc3339(&transfer.timestamp).map_err(|_| {
        invalid_custody("Transfer timestamp requires a valid date, time and UTC offset")
    })?;
    require_text(&transfer.released_by, "Missing transfer releaser")?;
    require_text(&transfer.received_by, "Missing transfer recipient")
}

// These workers own the transition from durable intent to an audited result.
// Generic history commands cannot authorize or replace their receipts.
fn require_generic_export(kind: &str) -> SqlResult<()> {
    if matches!(kind, "ntfs" | "search_jsonl") {
        return Err(rusqlite::Error::InvalidParameterName(
            "This export record is managed by the native export worker".into(),
        ));
    }
    Ok(())
}

impl ProjectDatabase {
    // ========================================================================
    // Export History Operations
    // ========================================================================

    /// Reconcile only local imaging jobs whose owning process has exited.
    /// Unknown owners (older records, another host) remain unconfirmed.
    pub(super) fn recover_interrupted_images(&self) -> SqlResult<()> {
        use sysinfo::{Pid, ProcessesToUpdate, System};
        let Some(host) = System::host_name() else {
            return Ok(());
        };
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT id, options_json FROM export_history WHERE status='in_progress' AND export_type IN ('e01','raw','l01','aff4') AND options_json IS NOT NULL")?;
        let jobs = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<SqlResult<Vec<_>>>()?;
        let mut system = System::new();
        for (id, json) in jobs {
            let Ok(opts) = serde_json::from_str::<serde_json::Value>(&json) else {
                continue;
            };
            let owner = &opts["coreOwner"];
            if owner["host"].as_str() != Some(&host) {
                continue;
            }
            let Some(pid) = owner["pid"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
            else {
                continue;
            };
            let pid = Pid::from_u32(pid);
            system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            if system.process(pid).is_some() {
                continue;
            }
            conn.execute("UPDATE export_history SET status='failed', manifest_hash=NULL, error='Acquisition interrupted. Output is unverified. Preserve and independently verify or reacquire.' WHERE id=?1 AND status='in_progress' AND options_json=?2",params![id,json])?;
        }
        Ok(())
    }

    /// Insert a new export record.
    pub fn insert_export(&self, record: &DbExportRecord) -> SqlResult<()> {
        require_generic_export(&record.export_type)?;
        if record.status == "completed" && matches!(record.export_type.as_str(), "raw" | "e01") {
            return Err(rusqlite::Error::InvalidParameterName(
                "Complete acquisitions through the recorded job".into(),
            ));
        }
        let mut options = record.options_json.clone();
        if record.status == "in_progress"
            && matches!(record.export_type.as_str(), "e01" | "raw" | "l01" | "aff4")
        {
            if let Ok(mut value @ serde_json::Value::Object(_)) =
                serde_json::from_str(options.as_deref().unwrap_or("{}"))
            {
                value["coreOwner"] = serde_json::json!({"host":sysinfo::System::host_name(),"pid":std::process::id()});
                options = Some(value.to_string());
            }
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO export_history (id, export_type, source_paths_json, destination, started_at, completed_at, initiated_by, status, total_files, total_bytes, archive_name, archive_format, compression_level, encrypted, manifest_hash, error, options_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                record.id, record.export_type, record.source_paths_json, record.destination,
                record.started_at, record.completed_at, record.initiated_by, record.status,
                record.total_files, record.total_bytes, record.archive_name, record.archive_format,
                record.compression_level, record.encrypted, record.manifest_hash, record.error,
                options,
            ],
        )?;
        Ok(())
    }

    /// Update an export record (typically to set completed_at/status/error)
    pub fn update_export(&self, record: &DbExportRecord) -> SqlResult<()> {
        require_generic_export(&record.export_type)?;
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        // Bind both the update and any receipt to the job that actually started.
        // An arbitrary caller must not relabel its examiner, origin or output.
        let changed = conn.execute(
            "UPDATE export_history SET completed_at = ?1, status = ?2, total_files = ?3, total_bytes = ?4,
             manifest_hash = ?5, error = ?6, options_json = COALESCE(?8, options_json)
             WHERE id = ?7 AND export_type = ?9 AND initiated_by = ?10 AND started_at = ?11
             AND source_paths_json = ?12 AND destination = ?13",
            params![
                record.completed_at, record.status, record.total_files, record.total_bytes,
                record.manifest_hash, record.error, record.id, record.options_json,record.export_type,
                record.initiated_by, record.started_at,record.source_paths_json,record.destination,
            ],
        )?;
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        if record.status == "completed" && matches!(record.export_type.as_str(), "raw" | "e01") {
            let receipt = record
                .options_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|v| v.get("manifest").cloned())
                .ok_or(rusqlite::Error::InvalidQuery)?;
            let path = format!("{}.core-manifest.json", record.destination);
            let digest = Self::receipt_digest(&path, &receipt)?;
            if record.manifest_hash.as_deref() != Some(digest) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let previous = Self::load_manifest_pins(&conn)?;
            if let Some(pin) = previous.get(&path) {
                if !pin.eq_ignore_ascii_case(digest) {
                    return Err(rusqlite::Error::InvalidParameterName(
                        "Conflicting acquisition manifest receipts".into(),
                    ));
                }
            } else {
                conn.execute(
                    "INSERT INTO activity_log (id,timestamp,user,category,action,description,file_path,details)
                     VALUES (?1,?2,?3,'export','acquisition_manifest',?4,?5,?6)",
                    params![uuid::Uuid::new_v4().to_string(),chrono::Utc::now().to_rfc3339(),record.initiated_by,
                    format!("Acquisition {} recorded with manifest SHA-256 {digest}",record.id),path,receipt.to_string()]
                )?;
            }
        }
        conn.commit()
    }

    fn receipt_digest<'a>(path: &str, receipt: &'a serde_json::Value) -> SqlResult<&'a str> {
        if receipt["path"].as_str() != Some(path) {
            return Err(rusqlite::Error::InvalidParameterName(
                "Manifest path mismatch".into(),
            ));
        }
        receipt["sha256"]
            .as_str()
            .filter(|value| value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or(rusqlite::Error::InvalidQuery)
    }

    /// Activity history retains the independently stored digest across reopen.
    pub fn manifest_pins(&self) -> SqlResult<std::collections::HashMap<String, String>> {
        Self::load_manifest_pins(&self.conn.lock())
    }

    fn load_manifest_pins(
        conn: &Connection,
    ) -> SqlResult<std::collections::HashMap<String, String>> {
        let mut stmt=conn.prepare(
            "SELECT file_path,details FROM activity_log WHERE action='acquisition_manifest' AND category='export'"
        )?;
        let mut pins = std::collections::HashMap::new();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            let json: String = row.get(1)?;
            let receipt: serde_json::Value =
                serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery)?;
            let digest = Self::receipt_digest(&path, &receipt)?.to_ascii_lowercase();
            if pins
                .insert(path, digest.clone())
                .is_some_and(|old| old != digest)
            {
                return Err(rusqlite::Error::InvalidParameterName(
                    "Conflicting acquisition manifest receipts".into(),
                ));
            }
        }
        Ok(pins)
    }

    /// Get all export records, most recent first
    pub fn get_exports(&self, limit: Option<i64>) -> SqlResult<Vec<DbExportRecord>> {
        let conn = self.conn.lock();
        let sql = format!(
            "SELECT id, export_type, source_paths_json, destination, started_at, completed_at, initiated_by, status, total_files, total_bytes, archive_name, archive_format, compression_level, encrypted, manifest_hash, error, options_json
             FROM export_history ORDER BY started_at DESC{}",
            limit.map(|l| format!(" LIMIT {}", l)).unwrap_or_default()
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            Ok(DbExportRecord {
                id: row.get(0)?,
                export_type: row.get(1)?,
                source_paths_json: row.get(2)?,
                destination: row.get(3)?,
                started_at: row.get(4)?,
                completed_at: row.get(5)?,
                initiated_by: row.get(6)?,
                status: row.get(7)?,
                total_files: row.get(8)?,
                total_bytes: row.get(9)?,
                archive_name: row.get(10)?,
                archive_format: row.get(11)?,
                compression_level: row.get(12)?,
                encrypted: row.get(13)?,
                manifest_hash: row.get(14)?,
                error: row.get(15)?,
                options_json: row.get(16)?,
            })
        })?;
        rows.collect()
    }

    /// Delete an export record by ID
    pub fn delete_export(&self, id: &str) -> SqlResult<()> {
        // Serialize the ownership check and delete against worker connections.
        let mut conn = self.conn.lock();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let active: Option<String> = tx
            .query_row(
                "SELECT export_type FROM export_history WHERE id=?1 AND status='in_progress'",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(kind) = active {
            require_generic_export(&kind)?;
        }
        tx.execute("DELETE FROM export_history WHERE id = ?1", params![id])?;
        tx.commit()
    }

    // ========================================================================
    // COC Item Operations (Form 7 per-evidence chain of custody)
    // ========================================================================
    // IMMUTABILITY MODEL (v5):
    //  - Items start as 'draft' and can be freely edited.
    //  - Once 'locked', fields can only be changed via `amend_coc_item`,
    //    which requires initials + date and creates an amendment record.
    //  - Items cannot be hard-deleted; only soft-deleted (status='voided').
    //  - All mutations are recorded in the coc_audit_log.
    // ========================================================================

    const COC_COLUMNS: &'static str = "id, coc_number, evidence_file_id, case_number, evidence_id, description, item_type,
            case_title, office, owner_name, owner_address, owner_phone, source,
            other_contact_name, other_contact_relation, other_contact_phone,
            collection_method, collection_method_other,
            make, model, serial_number, capacity, condition,
            acquisition_date, entered_custody_date, submitted_by, collected_date, received_by,
            received_location, storage_location, storage_class, storage_location_detail,
            reason_submitted, intake_hashes_json, notes,
            disposition, disposition_by, returned_to, destruction_date, disposition_date, disposition_notes,
            created_at, modified_at, status, locked_at, locked_by";

    fn read_item(row: &rusqlite::Row<'_>) -> SqlResult<DbCocItem> {
        Ok(DbCocItem {
            id: row.get(0)?,
            coc_number: row.get(1)?,
            evidence_file_id: row.get(2)?,
            case_number: row.get(3)?,
            evidence_id: row.get(4)?,
            description: row.get(5)?,
            item_type: row.get(6)?,
            case_title: row.get(7)?,
            office: row.get(8)?,
            owner_name: row.get(9)?,
            owner_address: row.get(10)?,
            owner_phone: row.get(11)?,
            source: row.get(12)?,
            other_contact_name: row.get(13)?,
            other_contact_relation: row.get(14)?,
            other_contact_phone: row.get(15)?,
            collection_method: row.get(16)?,
            collection_method_other: row.get(17)?,
            make: row.get(18)?,
            model: row.get(19)?,
            serial_number: row.get(20)?,
            capacity: row.get(21)?,
            condition: row.get(22)?,
            acquisition_date: row.get(23)?,
            entered_custody_date: row.get(24)?,
            submitted_by: row.get(25)?,
            collected_date: row.get(26)?,
            received_by: row.get(27)?,
            received_location: row.get(28)?,
            storage_location: row.get(29)?,
            storage_class: row.get(30)?,
            storage_location_detail: row.get(31)?,
            reason_submitted: row.get(32)?,
            intake_hashes_json: row.get(33)?,
            notes: row.get(34)?,
            disposition: row.get(35)?,
            disposition_by: row.get(36)?,
            returned_to: row.get(37)?,
            destruction_date: row.get(38)?,
            disposition_date: row.get(39)?,
            disposition_notes: row.get(40)?,
            created_at: row.get(41)?,
            modified_at: row.get(42)?,
            status: row.get(43)?,
            locked_at: row.get(44)?,
            locked_by: row.get(45)?,
        })
    }

    fn item_by_id(conn: &Connection, id: &str) -> SqlResult<Option<DbCocItem>> {
        conn.query_row(
            &format!("SELECT {} FROM coc_items WHERE id=?1", Self::COC_COLUMNS),
            [id],
            Self::read_item,
        )
        .optional()
    }

    pub fn get_coc_items(&self, case_number: Option<&str>) -> SqlResult<Vec<DbCocItem>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM coc_items WHERE status!='voided' AND (?1 IS NULL OR case_number=?1)
             ORDER BY coc_number,id",
            Self::COC_COLUMNS
        ))?;
        let rows = stmt.query_map([case_number], Self::read_item)?;
        rows.collect()
    }

    pub fn insert_coc_item(&self, item: &DbCocItem) -> SqlResult<()> {
        let mut lock = self.conn.lock();
        let tx = lock.transaction()?;
        if Self::item_by_id(&tx, &item.id)?.is_some() {
            return Err(invalid_custody("Custody ID already exists"));
        }
        self.write_item(&tx, item, "Unattributed", false)?;
        tx.commit()
    }

    pub fn upsert_coc_item(&self, item: &DbCocItem) -> SqlResult<()> {
        let mut lock = self.conn.lock();
        let tx = lock.transaction()?;
        self.write_item(&tx, item, "Unattributed", false)?;
        tx.commit()
    }

    /// Compare the actual stored record before accepting a snapshot. Timestamps
    /// maintained by the DB cannot be used to change the identity of a draft.
    fn write_item(
        &self,
        conn: &Connection,
        item: &DbCocItem,
        actor: &str,
        allow_locked_replay: bool,
    ) -> SqlResult<()> {
        require_text(&item.id, "Missing custody ID")?;
        let submitted_hashes = intake(item.intake_hashes_json.as_deref())?;
        let previous = Self::item_by_id(conn, &item.id)?;
        if let Some(stored) = &previous {
            let mut normalized = item.clone();
            normalized.created_at.clone_from(&stored.created_at);
            normalized.modified_at.clone_from(&stored.modified_at);
            if intake(stored.intake_hashes_json.as_deref())? == submitted_hashes {
                normalized
                    .intake_hashes_json
                    .clone_from(&stored.intake_hashes_json);
            }
            if stored.status == "voided" || (stored.status == "locked" && !allow_locked_replay) {
                return Err(invalid_custody("Custody item is immutable"));
            }
            if &normalized == stored {
                return Ok(());
            }
            if stored.status != "draft" {
                return Err(invalid_custody("Change locked fields by amendment"));
            }
        }
        if item.status != "draft" || item.locked_by.is_some() || item.locked_at.is_some() {
            return Err(invalid_custody(
                "Save a draft before locking the custody record",
            ));
        }
        conn.execute(
            "INSERT INTO coc_items (
                id, coc_number, evidence_file_id, case_number, evidence_id, description, item_type,
                case_title, office, owner_name, owner_address, owner_phone, source,
                other_contact_name, other_contact_relation, other_contact_phone,
                collection_method, collection_method_other,
                make, model, serial_number, capacity, condition,
                acquisition_date, entered_custody_date, submitted_by, collected_date, received_by,
                     received_location, storage_location, storage_class, storage_location_detail,
                     reason_submitted, intake_hashes_json, notes,
                disposition, disposition_by, returned_to, destruction_date, disposition_date, disposition_notes,
                created_at, modified_at, status, locked_at, locked_by
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16,
                ?17, ?18,
                ?19, ?20, ?21, ?22, ?23,
                ?24, ?25, ?26, ?27, ?28,
                     ?29, ?30, ?31, ?32, ?33, ?34, ?35,
                     ?36, ?37, ?38, ?39, ?40, ?41,
                     ?42, ?43, ?44, ?45, ?46
             ) ON CONFLICT(id) DO UPDATE SET
                coc_number=excluded.coc_number, evidence_file_id=excluded.evidence_file_id,
                case_number=excluded.case_number, evidence_id=excluded.evidence_id,
                description=excluded.description, item_type=excluded.item_type,
                case_title=excluded.case_title, office=excluded.office,
                owner_name=excluded.owner_name, owner_address=excluded.owner_address,
                owner_phone=excluded.owner_phone, source=excluded.source,
                other_contact_name=excluded.other_contact_name,
                other_contact_relation=excluded.other_contact_relation,
                other_contact_phone=excluded.other_contact_phone,
                collection_method=excluded.collection_method,
                collection_method_other=excluded.collection_method_other,
                make=excluded.make, model=excluded.model, serial_number=excluded.serial_number,
                capacity=excluded.capacity, condition=excluded.condition,
                acquisition_date=excluded.acquisition_date, entered_custody_date=excluded.entered_custody_date,
                submitted_by=excluded.submitted_by, collected_date=excluded.collected_date,
                received_by=excluded.received_by,
                received_location=excluded.received_location, storage_location=excluded.storage_location,
                storage_class=excluded.storage_class,
                storage_location_detail=excluded.storage_location_detail,
                reason_submitted=excluded.reason_submitted, intake_hashes_json=excluded.intake_hashes_json,
                notes=excluded.notes, disposition=excluded.disposition,
                disposition_by=excluded.disposition_by, returned_to=excluded.returned_to,
                destruction_date=excluded.destruction_date,
                disposition_date=excluded.disposition_date, disposition_notes=excluded.disposition_notes,
                modified_at=excluded.modified_at",
            params![
                item.id, item.coc_number, item.evidence_file_id, item.case_number,
                item.evidence_id, item.description, item.item_type,
                item.case_title, item.office, item.owner_name, item.owner_address, item.owner_phone, item.source,
                item.other_contact_name, item.other_contact_relation, item.other_contact_phone,
                item.collection_method, item.collection_method_other,
                item.make, item.model, item.serial_number, item.capacity,
                item.condition, item.acquisition_date, item.entered_custody_date,
                item.submitted_by, item.collected_date, item.received_by,
                item.received_location, item.storage_location, item.storage_class,
                item.storage_location_detail, item.reason_submitted,
                item.intake_hashes_json, item.notes,
                item.disposition, item.disposition_by, item.returned_to, item.destruction_date,
                item.disposition_date, item.disposition_notes,
                item.created_at, item.modified_at,
                item.status, item.locked_at, item.locked_by,
            ],
        )?;

        let after =
            Self::item_by_id(conn, &item.id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let action = if previous.is_some() {
            "draft_updated"
        } else {
            "created"
        };
        self.insert_coc_audit_internal(
            conn,
            &item.id,
            action,
            actor,
            &format!("Custody item {} {}", item.coc_number, action),
            Some(&serde_json::json!({"before":previous,"after":after}).to_string()),
        )
    }

    /// All item changes, transfer changes and audit events commit together.
    pub fn sync_coc_items(
        &self,
        snapshots: &[DbCocSnapshot],
        performed_by: Option<&str>,
    ) -> SqlResult<()> {
        let actor = performed_by
            .filter(|v| !v.trim().is_empty())
            .unwrap_or("Unattributed");
        let mut lock = self.conn.lock();
        let tx = lock.transaction()?;
        let mut ids = HashSet::new();
        let mut transfer_ids = HashSet::new();
        // Validate the entire set before deleting any existing transfers, so a
        // transfer ID cannot migrate between items by ordering a batch.
        for snapshot in snapshots {
            if !ids.insert(&snapshot.item.id) {
                return Err(invalid_custody("Duplicate custody item in save"));
            }
            self.write_item(&tx, &snapshot.item, actor, true)?;
            for tr in &snapshot.transfers {
                if tr.coc_item_id != snapshot.item.id || !transfer_ids.insert(&tr.id) {
                    return Err(invalid_custody(
                        "Duplicate or misattributed custody transfer",
                    ));
                }
                self.write_transfer(&tx, tr, actor)?;
            }
        }
        for snapshot in snapshots {
            for tr in Self::transfers_for(&tx, Some(&snapshot.item.id))? {
                if !transfer_ids.contains(&tr.id) {
                    self.remove_transfer(&tx, &tr, actor)?;
                }
            }
        }
        tx.commit()
    }

    /// Return the timestamp actually committed, so the wizard can replay it exactly.
    pub fn lock_coc_item(&self, id: &str, locked_by: &str) -> SqlResult<String> {
        require_text(locked_by, "Missing examiner on custody lock")?;
        let mut lock = self.conn.lock();
        let conn = lock.transaction()?;
        for transfer in Self::transfers_for(&conn, Some(id))? {
            validate_transfer_parties(&transfer)?;
        }
        let now = chrono::Utc::now().to_rfc3339();
        let affected = conn.execute(
            "UPDATE coc_items SET status = 'locked', locked_at = ?1, locked_by = ?2, modified_at = ?1
             WHERE id = ?3 AND status = 'draft'",
            params![now, locked_by, id],
        )?;
        if affected == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        self.insert_coc_audit_internal(
            &conn,
            id,
            "locked",
            locked_by,
            &format!("COC item locked by {}", locked_by),
            None,
        )?;
        conn.commit()?;
        Ok(now)
    }

    /// Amend a specific field on a locked COC item. Requires initials and date.
    /// Creates an amendment record and updates the field value.
    pub fn amend_coc_item(
        &self,
        coc_item_id: &str,
        field_name: &str,
        old_value: &str,
        new_value: &str,
        amended_by_initials: &str,
        reason: Option<&str>,
    ) -> SqlResult<DbCocAmendment> {
        require_text(amended_by_initials, "Missing amendment initials")?;
        let mut lock = self.conn.lock();
        let conn = lock.transaction()?;
        // Verify item exists and is locked
        let status: String = conn.query_row(
            "SELECT status FROM coc_items WHERE id = ?1",
            params![coc_item_id],
            |row| row.get(0),
        )?;
        if status != "locked" {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }

        let now = chrono::Utc::now().to_rfc3339();
        let amendment_id = uuid::Uuid::new_v4().to_string();

        // Validate field name is a real COC item column
        let valid_fields = [
            "coc_number",
            "evidence_file_id",
            "case_number",
            "evidence_id",
            "description",
            "item_type",
            "case_title",
            "office",
            "owner_name",
            "owner_address",
            "owner_phone",
            "source",
            "other_contact_name",
            "other_contact_relation",
            "other_contact_phone",
            "collection_method",
            "collection_method_other",
            "make",
            "model",
            "serial_number",
            "capacity",
            "condition",
            "acquisition_date",
            "entered_custody_date",
            "submitted_by",
            "collected_date",
            "received_by",
            "received_location",
            "storage_location",
            "storage_class",
            "storage_location_detail",
            "reason_submitted",
            "intake_hashes_json",
            "notes",
            "disposition",
            "disposition_by",
            "returned_to",
            "destruction_date",
            "disposition_date",
            "disposition_notes",
        ];
        if !valid_fields.contains(&field_name) {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "Invalid COC field name: {}",
                field_name
            )));
        }

        let stored: Option<String> = conn.query_row(
            &format!("SELECT {field_name} FROM coc_items WHERE id=?1"),
            [coc_item_id],
            |row| row.get(0),
        )?;
        if stored.as_deref().unwrap_or_default() != old_value {
            return Err(invalid_custody("Stale amendment. Reload the custody item"));
        }
        if field_name == "intake_hashes_json" {
            intake(Some(new_value))?;
        }
        // Insert amendment record
        conn.execute(
            "INSERT INTO coc_amendments (id, coc_item_id, field_name, old_value, new_value, amended_by_initials, amended_at, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                amendment_id, coc_item_id, field_name, old_value, new_value,
                amended_by_initials, now, reason,
            ],
        )?;

        // Apply the field update using parameterized UPDATE
        // We use a match to build the correct SQL since column names can't be parameterized
        let update_sql = format!(
            "UPDATE coc_items SET {} = ?1, modified_at = ?2 WHERE id = ?3",
            field_name
        );
        conn.execute(&update_sql, params![new_value, now, coc_item_id])?;

        // Audit
        let details = serde_json::json!({
            "field": field_name,
            "old_value": stored,
            "amendmentId":amendment_id,
            "new_value": new_value,
            "reason": reason,
        });
        self.insert_coc_audit_internal(
            &conn,
            coc_item_id,
            "amended",
            amended_by_initials,
            &format!("Field '{}' amended by {}", field_name, amended_by_initials),
            Some(&details.to_string()),
        )?;

        conn.commit()?;
        Ok(DbCocAmendment {
            id: amendment_id,
            coc_item_id: coc_item_id.to_string(),
            field_name: field_name.to_string(),
            old_value: old_value.to_string(),
            new_value: new_value.to_string(),
            amended_by_initials: amended_by_initials.to_string(),
            amended_at: now,
            reason: reason.map(|s| s.to_string()),
        })
    }

    /// Soft-delete (void) a COC item — sets status to 'voided'.
    /// The record remains in the database for audit purposes.
    pub fn delete_coc_item(&self, id: &str, voided_by: &str, reason: &str) -> SqlResult<()> {
        require_text(voided_by, "Missing examiner on void")?;
        let mut lock = self.conn.lock();
        let conn = lock.transaction()?;
        let now = chrono::Utc::now().to_rfc3339();
        if conn.execute(
            "UPDATE coc_items SET status = 'voided', modified_at = ?1 WHERE id = ?2 AND status!='voided'",
            params![now, id],
        )? != 1 {
            return Err(invalid_custody("Missing or already voided custody item"));
        }
        let details = serde_json::json!({ "reason": reason });
        self.insert_coc_audit_internal(
            &conn,
            id,
            "voided",
            voided_by,
            &format!("COC item voided by {} — {}", voided_by, reason),
            Some(&details.to_string()),
        )?;
        conn.commit()
    }

    /// Get amendments for a COC item
    pub fn get_coc_amendments(&self, coc_item_id: &str) -> SqlResult<Vec<DbCocAmendment>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, coc_item_id, field_name, old_value, new_value, amended_by_initials, amended_at, reason
             FROM coc_amendments WHERE coc_item_id = ?1 ORDER BY rowid",
        )?;
        let rows = stmt.query_map(params![coc_item_id], |row| {
            Ok(DbCocAmendment {
                id: row.get(0)?,
                coc_item_id: row.get(1)?,
                field_name: row.get(2)?,
                old_value: row.get(3)?,
                new_value: row.get(4)?,
                amended_by_initials: row.get(5)?,
                amended_at: row.get(6)?,
                reason: row.get(7)?,
            })
        })?;
        let mut amendments = rows.collect::<SqlResult<Vec<_>>>()?;
        amendments.sort_by_cached_key(|entry| EventTime::parse(&entry.amended_at));
        Ok(amendments)
    }

    /// Get audit log entries for a COC item (or all items if None).
    pub fn get_coc_audit_log(&self, coc_item_id: Option<&str>) -> SqlResult<Vec<DbCocAuditEntry>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, coc_item_id, action, performed_by, performed_at, summary, details_json
             FROM coc_audit_log WHERE (?1 IS NULL OR coc_item_id=?1) ORDER BY rowid",
        )?;
        let mut entries = stmt
            .query_map([coc_item_id], |row| {
                Ok(DbCocAuditEntry {
                    id: row.get(0)?,
                    coc_item_id: row.get(1)?,
                    action: row.get(2)?,
                    performed_by: row.get(3)?,
                    performed_at: row.get(4)?,
                    summary: row.get(5)?,
                    details_json: row.get(6)?,
                })
            })?
            .collect::<SqlResult<Vec<_>>>()?;
        entries.sort_by_cached_key(|entry| EventTime::parse(&entry.performed_at));
        Ok(entries)
    }

    /// Insert a COC audit log entry (internal helper — uses existing connection lock)
    fn insert_coc_audit_internal(
        &self,
        conn: &rusqlite::Connection,
        coc_item_id: &str,
        action: &str,
        performed_by: &str,
        summary: &str,
        details_json: Option<&str>,
    ) -> SqlResult<()> {
        // Never commit a generated audit event that cannot be read back.
        if summary.chars().nth(MAX_COC_AUDIT_CHARS).is_some()
            || details_json
                .is_some_and(|details| details.chars().nth(MAX_COC_AUDIT_CHARS).is_some())
        {
            return Err(invalid_custody(
                "Complete audit details exceed the custody history limit",
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO coc_audit_log (id, coc_item_id, action, performed_by, performed_at, summary, details_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, coc_item_id, action, performed_by, now, summary, details_json],
        )?;
        Ok(())
    }

    /// Record each affected parent inside the existing legacy path repair transaction.
    pub(crate) fn audit_coc_path_repair(
        &self,
        conn: &Connection,
        old: &str,
        new: &str,
    ) -> SqlResult<()> {
        let mut stmt = conn.prepare(
            "SELECT id FROM coc_items WHERE evidence_file_id=?1 AND evidence_file_id<>?2",
        )?;
        let ids = stmt.query_map(params![old, new], |row| row.get::<_, String>(0))?;
        let details =
            serde_json::json!({"oldEvidenceFileId": old, "newEvidenceFileId": new}).to_string();
        for id in ids {
            self.insert_coc_audit_internal(
                conn,
                &id?,
                "evidence_link_repaired",
                "CORE",
                "Resolved legacy project evidence path",
                Some(&details),
            )?;
        }
        Ok(())
    }

    /// Insert a COC audit log entry (public — acquires its own lock)
    pub fn insert_coc_audit_entry(&self, entry: &DbCocAuditEntry) -> SqlResult<()> {
        require_text(&entry.id, "Missing audit ID")?;
        require_text(&entry.performed_by, "Missing audit actor")?;
        require_text(&entry.performed_at, "Missing audit time")?;
        require_text(&entry.action, "Missing audit action")?;
        if matches!(
            entry.action.trim().to_ascii_lowercase().as_str(),
            "created"
                | "draft_updated"
                | "locked"
                | "amended"
                | "voided"
                | "transfer_added"
                | "transfer_updated"
                | "transfer_removed"
                | "evidence_link_repaired"
                | "imported"
        ) {
            return Err(invalid_custody(
                "Custody changes generate their own audit events",
            ));
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO coc_audit_log (id, coc_item_id, action, performed_by, performed_at, summary, details_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                entry.id, entry.coc_item_id, entry.action,
                entry.performed_by, entry.performed_at, entry.summary, entry.details_json,
            ],
        )?;
        Ok(())
    }

    // ========================================================================
    // COC Transfer Operations
    // ========================================================================

    const TRANSFER_COLUMNS: &'static str =
        "id,coc_item_id,timestamp,released_by,received_by,purpose,location,
           storage_location,storage_class,storage_location_detail,storage_date,method,notes";

    fn read_transfer(row: &rusqlite::Row<'_>) -> SqlResult<DbCocTransfer> {
        Ok(DbCocTransfer {
            id: row.get(0)?,
            coc_item_id: row.get(1)?,
            timestamp: row.get(2)?,
            released_by: row.get(3)?,
            received_by: row.get(4)?,
            purpose: row.get(5)?,
            location: row.get(6)?,
            storage_location: row.get(7)?,
            storage_class: row.get(8)?,
            storage_location_detail: row.get(9)?,
            storage_date: row.get(10)?,
            method: row.get(11)?,
            notes: row.get(12)?,
        })
    }

    fn transfer_by_id(conn: &Connection, id: &str) -> SqlResult<Option<DbCocTransfer>> {
        conn.query_row(
            &format!(
                "SELECT {} FROM coc_transfers WHERE id=?1",
                Self::TRANSFER_COLUMNS
            ),
            [id],
            Self::read_transfer,
        )
        .optional()
    }

    fn transfers_for(conn: &Connection, id: Option<&str>) -> SqlResult<Vec<DbCocTransfer>> {
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM coc_transfers WHERE (?1 IS NULL OR coc_item_id=?1) ORDER BY rowid",
            Self::TRANSFER_COLUMNS
        ))?;
        let mut transfers = stmt
            .query_map([id], Self::read_transfer)?
            .collect::<SqlResult<Vec<_>>>()?;
        // Keep the recorded timestamp exactly. Explicit offsets sort by instant,
        // while unzoned wall times remain in a separate, unconverted group.
        transfers.sort_by_cached_key(|tr| EventTime::parse(&tr.timestamp));
        Ok(transfers)
    }

    pub fn get_coc_transfers(&self, coc_item_id: &str) -> SqlResult<Vec<DbCocTransfer>> {
        Self::transfers_for(&self.conn.lock(), Some(coc_item_id))
    }

    pub fn get_all_coc_transfers(&self) -> SqlResult<Vec<DbCocTransfer>> {
        Self::transfers_for(&self.conn.lock(), None)
    }

    pub fn upsert_coc_transfer(&self, transfer: &DbCocTransfer) -> SqlResult<()> {
        let mut lock = self.conn.lock();
        let tx = lock.transaction()?;
        self.write_transfer(&tx, transfer, "Unattributed")?;
        tx.commit()
    }

    fn write_transfer(
        &self,
        conn: &Connection,
        transfer: &DbCocTransfer,
        actor: &str,
    ) -> SqlResult<()> {
        require_text(&transfer.id, "Missing transfer ID")?;
        let status: String = conn.query_row(
            "SELECT status FROM coc_items WHERE id=?1",
            [&transfer.coc_item_id],
            |r| r.get(0),
        )?;
        if !matches!(status.as_str(), "draft" | "locked") {
            return Err(invalid_custody("Cannot transfer a voided item"));
        }
        let previous = Self::transfer_by_id(conn, &transfer.id)?;
        if let Some(prior) = &previous {
            if prior.coc_item_id != transfer.coc_item_id {
                return Err(invalid_custody(
                    "Transfer ID belongs to another custody item",
                ));
            }
            if prior == transfer {
                return Ok(());
            }
            if status != "draft" {
                return Err(invalid_custody("Cannot edit a locked transfer"));
            }
        }
        if status == "locked" {
            validate_transfer_parties(transfer)?;
        }
        conn.execute(
            "INSERT INTO coc_transfers (
                id, coc_item_id, timestamp, released_by, received_by, purpose, location,
                storage_location, storage_class, storage_location_detail, storage_date, method, notes
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                timestamp=excluded.timestamp, released_by=excluded.released_by,
                received_by=excluded.received_by, purpose=excluded.purpose,
                location=excluded.location, storage_location=excluded.storage_location,
                storage_class=excluded.storage_class,
                storage_location_detail=excluded.storage_location_detail,
                storage_date=excluded.storage_date, method=excluded.method, notes=excluded.notes",
            params![
                transfer.id, transfer.coc_item_id, transfer.timestamp,
                transfer.released_by, transfer.received_by, transfer.purpose,
                transfer.location, transfer.storage_location, transfer.storage_class,
                transfer.storage_location_detail, transfer.storage_date, transfer.method,
                transfer.notes,
            ],
        )?;

        let action = if previous.is_some() {
            "transfer_updated"
        } else {
            "transfer_added"
        };
        self.insert_coc_audit_internal(
            conn,
            &transfer.coc_item_id,
            action,
            actor,
            &format!(
                "Transfer {} to {} ({})",
                transfer.released_by, transfer.received_by, transfer.purpose
            ),
            Some(&serde_json::json!({"before":previous,"after":transfer}).to_string()),
        )
    }

    fn remove_transfer(
        &self,
        conn: &Connection,
        transfer: &DbCocTransfer,
        actor: &str,
    ) -> SqlResult<()> {
        if conn.execute(
            "DELETE FROM coc_transfers WHERE id=?1 AND coc_item_id IN
             (SELECT id FROM coc_items WHERE status='draft')",
            [&transfer.id],
        )? != 1
        {
            return Err(invalid_custody("Cannot delete a locked or voided transfer"));
        }
        self.insert_coc_audit_internal(
            conn,
            &transfer.coc_item_id,
            "transfer_removed",
            actor,
            "Removed draft transfer",
            Some(&serde_json::json!({"before":transfer}).to_string()),
        )
    }

    pub fn delete_coc_transfer(&self, id: &str) -> SqlResult<()> {
        let mut lock = self.conn.lock();
        let tx = lock.transaction()?;
        let transfer =
            Self::transfer_by_id(&tx, id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        self.remove_transfer(&tx, &transfer, "Unattributed")?;
        tx.commit()
    }
}
