// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tests for project module.

#[cfg(test)]
mod project_tests {
    use super::super::*;
    use std::fs;

    #[test]
    fn test_project_new() {
        let project = FFXProject::new("/test/case-folder");
        assert_eq!(project.version, PROJECT_VERSION);
        assert_eq!(project.name, "case-folder");
        assert_eq!(project.root_path, "/test/case-folder");
        assert!(project.tabs.is_empty());
        assert!(project.active_tab_path.is_none());
        assert_eq!(project.app_version, Some(APP_VERSION.to_string()));
    }

    #[test]
    fn test_project_new_with_trailing_slash() {
        let project = FFXProject::new("/test/my-case");
        assert_eq!(project.name, "my-case");
    }

    #[test]
    fn test_project_default_save_path() {
        let project = FFXProject::new("/home/user/cases/case-001");
        let save_path = project.default_save_path();
        assert!(save_path.to_string_lossy().contains("case-001.cffx"));
    }

    #[test]
    fn test_get_default_project_path() {
        let path = get_default_project_path("/evidence/case-2024");
        assert!(path.to_string_lossy().contains("case-2024.cffx"));
    }

    #[test]
    fn test_project_touch() {
        let mut project = FFXProject::new("/test/case");
        let original_saved = project.saved_at.clone();

        // Small delay to ensure timestamp differs
        std::thread::sleep(std::time::Duration::from_millis(10));
        project.touch();

        assert_ne!(project.saved_at, original_saved);
        assert_eq!(project.app_version, Some(APP_VERSION.to_string()));
    }

    #[test]
    fn test_project_serialization_roundtrip() {
        let mut project = FFXProject::new("/test/case");
        project.tabs.push(ProjectTab {
            id: "tab_1".to_string(),
            tab_type: "evidence".to_string(),
            file_path: "evidence.E01".to_string(),
            name: "evidence.E01".to_string(),
            subtitle: None,
            order: 0,
            container_type: Some("E01".to_string()),
            document_path: None,
            entry_path: None,
            entry_container_path: None,
            entry_name: None,
            viewer_state: Default::default(),
            processed_db_path: None,
            processed_db_type: None,
            scroll_position: None,
            last_viewed: None,
        });
        project.active_tab_path = Some("evidence.E01".to_string());
        project.notes.push(ProjectNote {
            id: "note1".to_string(),
            target_type: "file".to_string(),
            target_path: Some("evidence.E01".to_string()),
            title: "Test Note".to_string(),
            content: "Test notes".to_string(),
            created_by: "tester".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            modified_at: chrono::Utc::now().to_rfc3339(),
            tags: vec!["important".to_string()],
            context: None,
            priority: None,
        });
        project.tags.push(ProjectTag {
            id: "tag1".to_string(),
            name: "important".to_string(),
            color: "#ff0000".to_string(),
            description: None,
            created_at: chrono::Utc::now().to_rfc3339(),
        });

        // Add hash history
        project.hash_history.files.insert(
            "evidence.E01".to_string(),
            vec![ProjectFileHash {
                timestamp_recorded: Some(true),
                source: Some("computed".into()),
                comparison_source: Some("history".into()),
                algorithm: "SHA-256".to_string(),
                hash_value: "abc123".to_string(),
                computed_at: chrono::Utc::now().to_rfc3339(),
                verification: None,
            }],
        );

        // Serialize and deserialize
        let json = serde_json::to_string(&project).unwrap();
        let deserialized: FFXProject = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.version, project.version);
        assert_eq!(deserialized.name, project.name);
        assert_eq!(deserialized.root_path, project.root_path);
        assert_eq!(deserialized.tabs.len(), 1);
        assert_eq!(
            deserialized.active_tab_path,
            Some("evidence.E01".to_string())
        );
        assert_eq!(deserialized.notes.len(), 1);
        assert_eq!(deserialized.tags.len(), 1);
        let history = &deserialized.hash_history.files["evidence.E01"][0];
        assert_eq!(history.timestamp_recorded, Some(true));
        assert_eq!(history.source.as_deref(), Some("computed"));
        assert_eq!(history.comparison_source.as_deref(), Some("history"));
        assert!(history.verification.is_none());
    }

    #[test]
    fn test_hash_history_legacy_source_absent() {
        let old: ProjectFileHash = serde_json::from_value(serde_json::json!({
            "algorithm":"MD5", "hash_value":"a".repeat(32),
            "computed_at":"2025-04-01T01:23:45Z"
        }))
        .unwrap();
        assert!(old.source.is_none() && old.comparison_source.is_none());
        assert!(old.verification.is_none());
        let saved = serde_json::to_value(old).unwrap();
        for field in [
            "source",
            "comparison_source",
            "verification",
            "timestamp_recorded",
        ] {
            assert!(saved.get(field).is_none());
        }
    }

    #[test]
    fn test_project_hash_history_default() {
        let history = ProjectHashHistory::default();
        assert!(history.files.is_empty());
    }

    #[test]
    fn test_project_ui_state_default() {
        let ui_state = ProjectUIState::default();
        assert_eq!(ui_state.left_panel_width, 300);
        assert_eq!(ui_state.right_panel_width, 300);
        assert!(!ui_state.left_panel_collapsed);
        assert!(!ui_state.right_panel_collapsed);
    }

    #[test]
    fn test_project_load_result_success() {
        let result = ProjectLoadResult {
            success: true,
            project: Some(FFXProject::new("/test")),
            error: None,
            warnings: None,
        };
        assert!(result.success);
        assert!(result.project.is_some());
    }

    #[test]
    fn test_project_load_result_failure() {
        let result = ProjectLoadResult {
            success: false,
            project: None,
            error: Some("File not found".to_string()),
            warnings: None,
        };
        assert!(!result.success);
        assert!(result.project.is_none());
        assert!(result.error.is_some());
    }

    #[test]
    fn test_project_save_result_success() {
        let result = ProjectSaveResult {
            success: true,
            path: Some("/test/case.cffx".to_string()),
            error: None,
        };
        assert!(result.success);
        assert!(result.path.is_some());
    }

    #[test]
    fn save_project_replaces_an_existing_file_and_preserves_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("case.cffx");
        let target = path.to_str().unwrap();
        let mut project = FFXProject::new("/test/case");
        assert!(save_project(&project, Some(target)).success);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }

        project.description = Some("Updated case".into());
        let result = save_project(&project, Some(target));
        assert!(result.success, "{:?}", result.error);
        assert_eq!(result.path.as_deref(), Some(target));
        assert_eq!(
            load_project(target).project.unwrap().description,
            project.description
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn oversized_serialized_project_preserves_the_last_readable_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("case.cffx");
        let target = path.to_str().unwrap();
        let mut project = FFXProject::new("/test/case");
        assert!(save_project(&project, Some(target)).success);
        let original = fs::read(&path).unwrap();

        // Each NUL becomes six bytes of JSON, exceeding the limit only after escaping.
        project.description = Some("\0".repeat(PROJECT_FILE_READ_MAX_BYTES as usize / 6 + 1));
        let result = save_project(&project, Some(target));
        assert!(!result.success);
        assert!(result.error.unwrap().contains("too large"));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(load_project(target).success);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_partial_write_preserves_the_original_and_removes_staging_file() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("case.cffx");
        fs::write(&path, b"last complete save").unwrap();

        let err = super::super::io::replace_project_file(&path, |file| {
            file.write_all(b"partial")?;
            Err(std::io::Error::other("simulated write failure"))
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "simulated write failure");
        assert_eq!(fs::read(&path).unwrap(), b"last complete save");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn save_project_cannot_replace_a_read_only_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("case.cffx");
        fs::write(&path, b"protected").unwrap();
        let original_permissions = fs::metadata(&path).unwrap().permissions();
        let mut protected = original_permissions.clone();
        protected.set_readonly(true);
        fs::set_permissions(&path, protected).unwrap();

        let result = save_project(&FFXProject::new("/test/case"), path.to_str());
        fs::set_permissions(&path, original_permissions).unwrap();
        assert!(!result.success);
        assert_eq!(fs::read(&path).unwrap(), b"protected");
    }

    #[cfg(unix)]
    #[test]
    fn save_project_preserves_a_symlink_and_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("original.cffx");
        let link = dir.path().join("alias.cffx");
        fs::write(&target, b"original").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let result = save_project(&FFXProject::new("/test/case"), link.to_str());
        assert!(!result.success);
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert_eq!(fs::read(&target).unwrap(), b"original");
    }

    #[test]
    fn test_project_constants() {
        assert_eq!(PROJECT_EXTENSION, ".cffx");
        // Verify version is set (compile-time constant)
        assert_eq!(PROJECT_VERSION, 2);
        assert!(!APP_VERSION.is_empty());
    }

    #[test]
    fn test_read_project_json_with_limit_rejects_oversized_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("huge.cffx");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(PROJECT_FILE_READ_MAX_BYTES + 1)
            .unwrap();

        let err = read_project_json_with_limit(&path, "test project").unwrap_err();
        assert!(err.contains("test project is too large"));
    }

    #[test]
    fn test_read_project_json_with_limit_rejects_invalid_utf8() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("invalid.cffx");
        std::fs::write(&path, [0xff]).unwrap();

        let err = read_project_json_with_limit(&path, "test project").unwrap_err();
        assert!(err.contains("Failed to decode test project as UTF-8"));
    }

    #[test]
    fn test_load_project_with_seed_cffx_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::test_fixtures::project_paths(dir.path());
        assert!(!paths.is_empty());
        for path in paths {
            let path_str = path
                .to_str()
                .unwrap_or_else(|| panic!("seed project path is not UTF-8: {}", path.display()));
            let result = load_project(path_str);

            assert!(
                result.success,
                "seed project load failed for {path_str}: {:?}",
                result.error
            );

            let project = result
                .project
                .unwrap_or_else(|| panic!("seed project load returned no project for {path_str}"));
            assert!(
                !project.name.trim().is_empty(),
                "seed project name is empty for {path_str}"
            );
            assert!(
                !project.root_path.trim().is_empty(),
                "seed project root path is empty for {path_str}"
            );
        }
    }

    #[test]
    fn local_project_files_from_env_load() {
        let Ok(paths) = std::env::var("CORE_FFX_PROJECT_LOAD_CHECKS") else {
            return;
        };
        let paths: Vec<_> = paths
            .split(';')
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .collect();
        assert!(
            !paths.is_empty(),
            "CORE_FFX_PROJECT_LOAD_CHECKS was set but no paths were provided"
        );

        for path in paths {
            let result = load_project(path);
            assert!(result.success, "failed to load {path}: {:?}", result.error);
            let project = result.project.expect("successful load returns project");
            assert!(
                std::path::Path::new(&project.root_path).is_absolute(),
                "project root should resolve absolute for {path}: {}",
                project.root_path
            );
            for tab in &project.tabs {
                assert!(
                    std::path::Path::new(&tab.file_path).is_absolute(),
                    "tab path should resolve absolute for {path}: {}",
                    tab.file_path
                );
            }
        }
    }
}
