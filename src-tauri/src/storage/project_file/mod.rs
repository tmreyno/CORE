// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Project file I/O — save, load, and path helper functions.

pub(crate) mod migration;

use crate::project::types::{ProjectLoadResult, ProjectSaveResult};
use crate::project::{FFXProject, PROJECT_EXTENSION, PROJECT_VERSION};
use migration::{make_paths_absolute, make_paths_relative, migrate_project};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

// Old manifests predate project_id. Resolve their identity consistently across
// independent reads until their next save persists the generated ID.
pub(crate) fn parse_manifest(json: &str) -> serde_json::Result<FFXProject> {
    use sha2::{Digest, Sha256};
    let mut project: FFXProject = serde_json::from_str(json)?;
    if project.project_id.trim().is_empty() {
        project.project_id = format!("legacy-{:x}", Sha256::digest(json.as_bytes()));
    }
    Ok(project)
}

#[cfg(test)]
fn crash_boundary(stage: &str) {
    if std::env::var("CORE_TEST_CRASH_SAVE").as_deref() == Ok(stage) {
        std::process::exit(77);
    }
}

pub(crate) const PROJECT_FILE_READ_MAX_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn read_project_json_with_limit(path: &Path, label: &str) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|e| format!("Failed to stat {}: {}", label, e))?;
    if metadata.len() > PROJECT_FILE_READ_MAX_BYTES {
        return Err(format!(
            "{} is too large: {} bytes > {} bytes",
            label,
            metadata.len(),
            PROJECT_FILE_READ_MAX_BYTES
        ));
    }

    let file = fs::File::open(path).map_err(|e| format!("Failed to read {}: {}", label, e))?;
    let mut limited = file.take(PROJECT_FILE_READ_MAX_BYTES.saturating_add(1));
    let mut bytes = Vec::with_capacity(metadata.len().min(PROJECT_FILE_READ_MAX_BYTES) as usize);
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read {}: {}", label, e))?;

    if bytes.len() as u64 > PROJECT_FILE_READ_MAX_BYTES {
        return Err(format!(
            "{} is too large: read more than {} bytes",
            label, PROJECT_FILE_READ_MAX_BYTES
        ));
    }

    String::from_utf8(bytes).map_err(|e| format!("Failed to decode {} as UTF-8: {}", label, e))
}

/// Get the default project file path for a given root directory
pub fn get_default_project_path(root_path: &str) -> PathBuf {
    let root = Path::new(root_path);
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled");
    let parent = root.parent().unwrap_or(root);
    let filename = format!("{}{}", name, PROJECT_EXTENSION);
    parent.join(filename)
}

/// Check if a project file exists for the given root directory
pub fn project_exists(root_path: &str) -> Option<PathBuf> {
    let project_path = get_default_project_path(root_path);
    if project_path.exists() {
        Some(project_path)
    } else {
        None
    }
}

/// Check if a project exists and return its path
pub fn check_project_exists(root_path: &str) -> Option<String> {
    project_exists(root_path).map(|p| p.to_string_lossy().to_string())
}

/// Stage a complete replacement on the destination filesystem. Dropping the
/// temporary file on any error leaves the last saved project intact.
pub(crate) fn replace_project_file(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let permissions = match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Project destination must be a regular file",
                ));
            }
            if metadata.permissions().readonly() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Project file is read-only",
                ));
            }
            // Rename alone can replace a file even when this user cannot write it.
            fs::OpenOptions::new().write(true).open(path)?;
            Some(metadata.permissions())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staged = tempfile::Builder::new()
        .prefix(".core-project-")
        .suffix(".partial")
        .tempfile_in(dir)?;
    write(staged.as_file_mut())?;
    staged.flush()?;
    if let Some(permissions) = permissions {
        staged.as_file().set_permissions(permissions)?;
    }
    staged.as_file().sync_all()?;
    #[cfg(test)]
    crash_boundary("prepared");
    staged.persist(path).map_err(|err| err.error)?;
    #[cfg(test)]
    crash_boundary("published");

    // The replacement is already visible. A directory sync failure cannot
    // restore the previous file, so don't report an uncommitted save.
    #[cfg(unix)]
    if let Err(err) = fs::File::open(dir).and_then(|d| d.sync_all()) {
        warn!("Could not sync project directory after save: {err}");
    }
    Ok(())
}

/// Save a project to the specified path
/// Paths are converted to relative for portability across computers.
pub fn save_project(project: &FFXProject, path: Option<&str>) -> ProjectSaveResult {
    save_snapshot(project, path, &mut None)
}

pub(crate) fn snapshot_digest(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

/// Remember only bytes that were actually published, never a failed candidate.
pub(crate) fn save_snapshot(
    project: &FFXProject,
    path: Option<&str>,
    digest: &mut Option<[u8; 32]>,
) -> ProjectSaveResult {
    let save_path = match path {
        Some(p) => PathBuf::from(p),
        None => project.default_save_path(),
    };

    info!("Saving project to: {:?}", save_path);

    // Get the directory containing the project file for relative path calculation
    let project_dir = save_path.parent().unwrap_or(Path::new("."));

    // Clone and convert to relative paths for portability
    let mut portable_project = project.clone();
    make_paths_relative(&mut portable_project, project_dir);

    let json = match serde_json::to_vec_pretty(&portable_project) {
        Ok(json) => json,
        Err(e) => {
            warn!("Failed to serialize project: {}", e);
            return ProjectSaveResult {
                success: false,
                path: None,
                error: Some(format!("Failed to serialize: {}", e)),
            };
        }
    };
    if json.len() as u64 > PROJECT_FILE_READ_MAX_BYTES {
        return ProjectSaveResult {
            success: false,
            path: None,
            error: Some(format!(
                "Project file is too large: {} bytes > {} bytes",
                json.len(),
                PROJECT_FILE_READ_MAX_BYTES
            )),
        };
    }
    if let Err(e) = replace_project_file(&save_path, |file| file.write_all(&json)) {
        warn!("Failed to write project file: {}", e);
        return ProjectSaveResult {
            success: false,
            path: None,
            error: Some(format!("Failed to write file: {}", e)),
        };
    }
    info!(
        "Project saved successfully with portable paths: {} bytes",
        json.len()
    );
    *digest = Some(snapshot_digest(&json));
    ProjectSaveResult {
        success: true,
        path: Some(save_path.to_string_lossy().to_string()),
        error: None,
    }
}

/// Load a project from the specified path
pub fn load_project(path: &str) -> ProjectLoadResult {
    info!("Loading project from: {}", path);

    let path = Path::new(path);
    if !path.exists() {
        return ProjectLoadResult {
            success: false,
            project: None,
            error: Some("Project file not found".to_string()),
            warnings: None,
        };
    }

    // Get the directory containing the project file for resolving relative paths
    let project_dir = path.parent().unwrap_or(Path::new("."));

    match read_project_json_with_limit(path, "project file") {
        Ok(json) => {
            let file_size_kb = json.len() / 1024;
            info!("Project file read: {} KB", file_size_kb);
            match parse_manifest(&json) {
                Ok(mut project) => {
                    let mut warnings: Vec<String> = Vec::new();

                    // Convert relative paths to absolute for this machine
                    make_paths_absolute(&mut project, project_dir);

                    // Handle version migration
                    if project.version < PROJECT_VERSION {
                        info!(
                            "Migrating project from version {} to {}",
                            project.version, PROJECT_VERSION
                        );
                        migrate_project(&mut project);
                        warnings.push(format!(
                            "Project was migrated from version {} to {}. Save to update the file.",
                            project.version, PROJECT_VERSION
                        ));
                        project.version = PROJECT_VERSION;
                    } else if project.version > PROJECT_VERSION {
                        warn!(
                            "Project file version {} is newer than supported version {}",
                            project.version, PROJECT_VERSION
                        );
                        warnings.push(format!(
                            "This project was created with a newer version of CORE-FFX (v{}). Some features may not work correctly.",
                            project.version
                        ));
                    }

                    info!(
                        "Project loaded with resolved paths: {} ({} tabs)",
                        project.name,
                        project.tabs.len()
                    );
                    ProjectLoadResult {
                        success: true,
                        project: Some(project),
                        error: None,
                        warnings: if warnings.is_empty() {
                            None
                        } else {
                            Some(warnings)
                        },
                    }
                }
                Err(e) => {
                    warn!("Failed to parse project file: {}", e);
                    ProjectLoadResult {
                        success: false,
                        project: None,
                        error: Some(format!("Failed to parse project: {}", e)),
                        warnings: None,
                    }
                }
            }
        }
        Err(e) => {
            warn!("Failed to read project file: {}", e);
            ProjectLoadResult {
                success: false,
                project: None,
                error: Some(format!("Failed to read file: {}", e)),
                warnings: None,
            }
        }
    }
}
