//! Faults are confined to fresh temporary directories. Crash tests kill only the test child.
use super::{ewf_export, raw_export};
use crate::project_db::ProjectDatabase;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
const MIB: usize = 1024 * 1024;

fn fixture(root: &Path) -> String {
    let block: Vec<_> = (0..65536)
        .scan(17u32, |v, _| {
            *v = v.wrapping_mul(1664525).wrapping_add(1013904223);
            Some((*v >> 24) as u8)
        })
        .collect();
    // Cross the EWF verifier's 8 MiB read boundary. Vary each block so
    // dropped or reordered segments cannot produce the same digest.
    let mut bytes = block.repeat(160);
    for (index, chunk) in bytes.chunks_mut(block.len()).enumerate() {
        chunk[0] = index as u8;
    }
    fs::write(root.join("src"), &bytes).unwrap();
    hex::encode(Sha256::digest(bytes))
}

fn acquire(root: &Path, base: &Path, kind: &str, mode: &str) -> Result<Option<String>, String> {
    let src = root.join("src");
    let opts = serde_json::json!({
        "outputPath": base, "sourcePaths": [src], "compression": "none",
        "format": "encase6", "segmentSize": 2*MIB,
        "verifyAfterWrite": mode != "skip-cancel" && mode != "skip"
    });
    let mut fired = false;
    let mut complete = false;
    let mut event = |phase: &str, pct: f64| {
        if phase == "Complete" {
            complete = true;
        }
        if fired {
            return;
        }
        let trigger = match mode {
            "final" | "skip-cancel" | "crash-final" => phase.starts_with("Finalizing"),
            "verify" | "crash-verify" => phase.starts_with("Verifying") && pct > 50.,
            "read" => phase == "Initializing",
            "last" => phase.starts_with("Verifying") && pct >= 99.,
            "clean" | "skip" | "preflight" => false,
            _ => phase.starts_with("Writing") && pct > 0.,
        };
        if !trigger {
            return;
        }
        fired = true;
        eprintln!("{kind} {mode} at {phase} {pct}%");
        match mode {
            "read" => {
                fs::remove_file(&src).unwrap();
                fs::create_dir(&src).unwrap();
            }
            "short" | "grow" => fs::OpenOptions::new()
                .write(true)
                .open(&src)
                .unwrap()
                .set_len(if mode == "short" {
                    MIB as u64
                } else {
                    11 * MIB as u64
                })
                .unwrap(),
            "full" => {
                // Hard cap, even if the operator supplied the wrong scratch volume.
                let dir = base.parent().unwrap();
                assert!(
                    crate::services::acquisition::image::nix_stat(dir)
                        .unwrap()
                        .available_space
                        < 36 * MIB as u64
                );
                let mut filler = fs::File::create_new(dir.join("filler")).unwrap();
                use std::io::Write;
                assert_eq!(
                    (0..36 * MIB / 4096)
                        .try_for_each(|_| filler.write_all(&[1; 4096]))
                        .unwrap_err()
                        .kind(),
                    std::io::ErrorKind::StorageFull
                );
                let remaining = crate::services::acquisition::image::nix_stat(dir)
                    .unwrap()
                    .available_space;
                eprintln!("scratch free bytes after fill: {remaining}");
                assert!(remaining < MIB as u64);
            }
            m if m.starts_with("crash") => {
                fs::write(root.join("phase"), phase).unwrap();
                std::process::exit(86);
            }
            _ => {
                let path = base.to_str().unwrap().to_owned();
                assert!(if kind == "raw" {
                    raw_export::raw_cancel_export(path)
                } else {
                    ewf_export::ewf_cancel_export(path)
                }
                .unwrap());
            }
        }
    };
    let result = if kind == "raw" {
        raw_export::create_image(serde_json::from_value(opts).unwrap(), |p| {
            event(&p.phase, p.percent)
        })
        .map(|r| r.verified_sha256)
    } else {
        ewf_export::create_image(serde_json::from_value(opts).unwrap(), |p| {
            event(&p.phase, p.percent)
        })
        .map(|r| r.verified_sha256)
    };
    assert_eq!(complete, result.is_ok());
    if let Err(e) = &result {
        eprintln!("{kind} {mode}: {e}");
    }
    result
}

#[test]
fn cancel_and_read_failure() {
    for kind in ["raw", "e01"] {
        for mode in [
            "write",
            "final",
            "verify",
            "last",
            "skip-cancel",
            "read",
            "short",
            "grow",
            "skip",
        ] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let out = root.join("out");
            fs::create_dir(&out).unwrap();
            let expected = fixture(root);
            let result = acquire(root, &out.join("image"), kind, mode);
            if mode == "skip" {
                assert_eq!(result.unwrap(), None);
                continue;
            }
            let err = result.unwrap_err();
            if matches!(mode, "short" | "grow" | "write" | "read") {
                assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
            } else {
                assert!(out.join("image.core-pending").exists());
            }
            if mode == "read" {
                assert!(err.contains("src"), "{err}");
                fs::remove_dir(root.join("src")).unwrap();
                fixture(root);
            } else if mode == "short" || mode == "grow" {
                assert!(err.contains("src"));
                fixture(root);
            } else {
                assert!(err.to_lowercase().contains("cancel"));
            }
            assert_eq!(
                acquire(root, &out.join("retry"), kind, "clean").unwrap(),
                Some(expected)
            );
        }
    }
}

#[test]
#[ignore = "invoked only by crash_recovery"]
fn crash_worker() {
    let root = std::env::current_dir().unwrap();
    let kind = std::env::var("CORE_TEST_KIND").unwrap();
    let mode = std::env::var("CORE_TEST_CRASH").unwrap();
    let db_path = root.join("test.ffxdb");
    let db = ProjectDatabase::open(&db_path).unwrap();
    // Windows verbatim paths from current_dir require native separators.
    let base = root.join("out").join("image");
    let record = serde_json::from_value(serde_json::json!({
        "id": "job",
        "exportType": kind,
        "destination": base,
        "sourcePathsJson": "[]",
        "startedAt": "2026-01-01",
        "initiatedBy": "test",
        "status": "in_progress",
        "totalFiles": 1,
        "totalBytes": 0,
        "encrypted": false,
    }))
    .unwrap();
    db.insert_export(&record).unwrap();
    assert_eq!(
        ProjectDatabase::open(&db_path)
            .unwrap()
            .get_exports(None)
            .unwrap()[0]
            .status,
        "in_progress"
    );
    acquire(&root, &base, &kind, &mode).unwrap();
    panic!("crash trigger missed");
}

#[test]
fn crash_recovery() {
    for kind in ["raw", "e01"] {
        for mode in ["crash-write", "crash-final", "crash-verify"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let out = root.join("out");
            fs::create_dir(&out).unwrap();
            let expected = fixture(root);
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .current_dir(root)
                .args([
                    "--exact",
                    "commands::interruption_tests::crash_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("CORE_TEST_KIND", kind)
                .env("CORE_TEST_CRASH", mode)
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(86));
            let db = ProjectDatabase::open(&root.join("test.ffxdb")).unwrap();
            let r = &db.get_exports(None).unwrap()[0];
            assert_eq!(r.status, "failed");
            assert!(r.manifest_hash.is_none());
            assert!(r.error.as_ref().unwrap().contains("unverified"));
            assert!(out.join("image.core-pending").exists());
            let original = out.join(if kind == "raw" {
                "image.dd"
            } else {
                "image.E01"
            });
            let bytes = fs::read(&original).unwrap();
            assert!(acquire(root, &out.join("image"), kind, "clean").is_err());
            assert_eq!(bytes, fs::read(original).unwrap());
            assert_eq!(
                acquire(root, &out.join("retry"), kind, "clean").unwrap(),
                Some(expected)
            );
        }
    }
}

#[test]
#[ignore = "requires a dedicated empty 32 MiB disposable volume in CORE_TEST_VOLUME"]
fn disk_full() {
    let volume = std::env::var("CORE_TEST_VOLUME").unwrap();
    for kind in ["raw", "e01"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let out = tempfile::tempdir_in(&volume).unwrap();
        let expected = fixture(root);
        let session = out.path().join("test.acquisition.json");
        let checkpoint = r#"{"status":"in_progress","verified":false}"#;
        super::system::write_text_file_blocking(
            session.to_str().unwrap().into(),
            checkpoint.into(),
        )
        .unwrap();
        let err = acquire(root, &out.path().join("image"), kind, "full").unwrap_err();
        assert!(!err.contains("cancel"));
        let err = acquire(root, &out.path().join("pre"), kind, "preflight").unwrap_err();
        assert!(err.to_lowercase().contains("space"));
        assert!(super::system::write_text_file_blocking(
            session.to_str().unwrap().into(),
            "x".repeat(10 * MIB)
        )
        .is_err());
        assert_eq!(fs::read_to_string(&session).unwrap(), checkpoint);
        fs::remove_file(session).unwrap();
        fs::remove_file(out.path().join("filler")).unwrap();
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
        assert_eq!(
            acquire(root, &out.path().join("retry"), kind, "clean").unwrap(),
            Some(expected)
        );
    }
}
