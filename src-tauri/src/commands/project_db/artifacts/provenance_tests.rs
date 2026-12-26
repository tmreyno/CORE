// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details

use super::*;
use crate::common::EvidenceSourceRef;
use crate::project_db::ProjectDatabase;

fn evidence() -> DbEvidenceFile {
    DbEvidenceFile {
        id: "disk".into(),
        path: "/case/disk.E01".into(),
        filename: "disk.E01".into(),
        container_type: "e01".into(),
        total_size: 1024,
        segment_count: 1,
        discovered_at: "2026-01-02T03:04:05Z".into(),
        modified: None,
        created: None,
    }
}

fn artifact(entry: &str) -> NormalizedArtifact {
    let source_ref = EvidenceSourceRef::VfsEntry {
        container_path: evidence().path,
        entry_path: entry.into(),
        container_type: Some("e01".into()),
    };
    NormalizedArtifact {
        id: "record".into(),
        source_id: source_ref.display_id(),
        source_ref,
        name: "History".into(),
        size: 12,
        extension: None,
        mime_type: None,
        type_description: "Database".into(),
        category: "database".into(),
        confidence: "high".into(),
        is_text: false,
        content_preview: None,
        metadata: BTreeMap::new(),
    }
}

fn record(entry: &str) -> DbNormalizedArtifact {
    normalized_to_db_artifact(&artifact(entry), Some(evidence().id), "test".into()).unwrap()
}

#[test]
fn provenance_requires_lossless_matching_identifiers() {
    assert!(resolve_evidence_id(Some(&evidence()), Some("other".into())).is_err());
    let mut data = artifact(&"x".repeat(4096));
    assert!(normalized_to_db_artifact(&data, None, "test".into()).is_err());
    data = artifact("/a");
    data.source_id = "/b".into();
    assert!(normalized_to_db_artifact(&data, None, "test".into()).is_err());
}

#[test]
fn failed_artifact_batch_rolls_back_parent_and_all_children() {
    let dir = tempfile::tempdir().unwrap();
    let db = ProjectDatabase::open(&dir.path().join("test.ffxdb")).unwrap();
    let first = record("/a/History");
    let mut second = record("/b/History");
    second.id = "second".into();
    second.size = -1;
    for bad in [second, first.clone()] {
        assert!(
            persistence::persist_records(&db, Some(&evidence()), &[first.clone(), bad]).is_err()
        );
        assert!(db.get_artifact("record").unwrap().is_none());
        assert!(db.get_evidence_files().unwrap().is_empty());
    }
}

#[test]
fn artifact_binding_survives_reopen_and_cannot_be_reassigned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.ffxdb");
    let row = record("/user/History");
    let db = ProjectDatabase::open(&path).unwrap();
    persistence::persist_records(&db, Some(&evidence()), std::slice::from_ref(&row)).unwrap();
    drop(db);
    let db = ProjectDatabase::open(&path).unwrap();
    let mut other = evidence();
    other.id = "other".into();
    other.path = "/case/other.E01".into();
    let mut different_parent = row.clone();
    different_parent.evidence_file_id = Some(other.id.clone());
    assert!(persistence::persist_records(&db, Some(&other), &[different_parent]).is_err());
    assert_eq!(db.get_evidence_files().unwrap().len(), 1);
    assert!(persistence::persist_records(&db, None, &[record("/different/History")]).is_err());
    let mut ambiguous = row.clone();
    ambiguous.source_ref_json =
        ambiguous
            .source_ref_json
            .replacen('{', r#"{"entryPath":"/user/History","#, 1);
    assert!(persistence::persist_records(&db, None, &[ambiguous]).is_err());
    let mut legacy = row.clone();
    legacy.source_ref_json = legacy
        .source_ref_json
        .replace("entry_path", "entryPath")
        .replace("container_path", "containerPath")
        .replace("container_type", "containerType");
    persistence::persist_records(&db, None, &[legacy]).unwrap();
    let found = db.get_artifact(&row.id).unwrap().unwrap();
    assert_eq!(found.evidence_file_id, row.evidence_file_id);
    assert_eq!(found.source_id, row.source_id);
}

#[test]
fn malformed_hive_does_not_create_verified_identity() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config/SYSTEM");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"regf invalid bytes").unwrap();
    let source: HashSourceInput = serde_json::from_value(serde_json::json!({"path":file})).unwrap();
    let mut a = artifact("/config/SYSTEM");
    a.metadata
        .insert("system.manufacturer".into(), "untrusted".into());
    tauri::async_runtime::block_on(enrich_system_identity_artifact_metadata(&source, &mut a))
        .unwrap();
    assert!(!a.metadata.contains_key("system.manufacturer"));
    assert_eq!(a.metadata["system.identityStatus"], "unavailable");
    assert_ne!(a.confidence, "high");
}

#[test]
fn artifact_batch_cannot_follow_a_window_to_another_open_instance() {
    use crate::commands::project_db::PROJECT_DBS;
    let dir = tempfile::tempdir().unwrap();
    let label = "isolation-artifact";
    let path = dir.path().join("first.ffxdb");
    PROJECT_DBS
        .lock()
        .insert(label.into(), ProjectDatabase::open(&path).unwrap());
    let owner = ProjectOwner::capture(label).unwrap();
    PROJECT_DBS.lock().remove(label);
    for destination in [path, dir.path().join("second.ffxdb")] {
        PROJECT_DBS
            .lock()
            .insert(label.into(), ProjectDatabase::open(&destination).unwrap());
        assert!(persistence::save(&owner, Some(&evidence()), &[record("/late")]).is_err());
        let db = PROJECT_DBS.lock().remove(label).unwrap();
        assert!(db.get_artifact("record").unwrap().is_none());
        assert!(db.get_evidence_files().unwrap().is_empty());
    }
}
