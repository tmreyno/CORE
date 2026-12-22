// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::source_cache::{
    artifact_source_cache_get, artifact_source_cache_insert, artifact_source_cache_key,
    copy_artifact_source,
};
use super::{
    insert_joined_metadata, insert_trimmed_metadata, push_unique_limited, truncate_metadata_value,
    MAX_SYSTEM_IDENTITY_LIST_ITEMS, MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
};
use crate::common::{EvidenceByteSource, EvidenceSourceRef};
use notatin::cell_value::CellValue;
use notatin::parser_builder::ParserBuilder;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const REGISTRY_IDENTITY_SOURCE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const REGISTRY_IDENTITY_SOURCE_CACHE_MAX_ENTRIES: usize = 16;

#[derive(Clone, Copy)]
pub(super) struct RegistryStringMapping {
    pub(super) value_name: &'static str,
    pub(super) metadata_key: &'static str,
}

static REGISTRY_IDENTITY_SOURCE_CACHE: LazyLock<Mutex<HashMap<String, PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) const WINDOWS_SYSTEM_INFORMATION_REGISTRY_VALUES: &[RegistryStringMapping] = &[
    RegistryStringMapping {
        value_name: "SystemManufacturer",
        metadata_key: "system.manufacturer",
    },
    RegistryStringMapping {
        value_name: "SystemProductName",
        metadata_key: "system.model",
    },
    RegistryStringMapping {
        value_name: "SystemProductVersion",
        metadata_key: "system.productVersion",
    },
    RegistryStringMapping {
        value_name: "SystemSKU",
        metadata_key: "system.sku",
    },
    RegistryStringMapping {
        value_name: "SystemFamily",
        metadata_key: "system.family",
    },
    RegistryStringMapping {
        value_name: "SystemSerialNumber",
        metadata_key: "system.serialNumber",
    },
    RegistryStringMapping {
        value_name: "BaseBoardManufacturer",
        metadata_key: "system.baseboardManufacturer",
    },
    RegistryStringMapping {
        value_name: "BaseBoardProduct",
        metadata_key: "system.baseboardProduct",
    },
    RegistryStringMapping {
        value_name: "BaseBoardVersion",
        metadata_key: "system.baseboardVersion",
    },
    RegistryStringMapping {
        value_name: "BIOSVendor",
        metadata_key: "system.biosVendor",
    },
    RegistryStringMapping {
        value_name: "BIOSVersion",
        metadata_key: "system.biosVersion",
    },
    RegistryStringMapping {
        value_name: "BIOSReleaseDate",
        metadata_key: "system.biosReleaseDate",
    },
    RegistryStringMapping {
        value_name: "SystemBiosVersion",
        metadata_key: "system.systemBiosVersion",
    },
    RegistryStringMapping {
        value_name: "VideoBiosVersion",
        metadata_key: "system.videoBiosVersion",
    },
    RegistryStringMapping {
        value_name: "ComputerHardwareId",
        metadata_key: "system.hardwareId",
    },
    RegistryStringMapping {
        value_name: "ComputerHardwareIds",
        metadata_key: "system.hardwareIds",
    },
];

pub(super) const WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES: &[RegistryStringMapping] = &[
    RegistryStringMapping {
        value_name: "ProductName",
        metadata_key: "system.osName",
    },
    RegistryStringMapping {
        value_name: "DisplayVersion",
        metadata_key: "system.osDisplayVersion",
    },
    RegistryStringMapping {
        value_name: "CurrentBuild",
        metadata_key: "system.osBuild",
    },
    RegistryStringMapping {
        value_name: "CurrentBuildNumber",
        metadata_key: "system.osBuildNumber",
    },
    RegistryStringMapping {
        value_name: "UBR",
        metadata_key: "system.osUpdateBuildRevision",
    },
    RegistryStringMapping {
        value_name: "BuildLab",
        metadata_key: "system.osBuildLab",
    },
    RegistryStringMapping {
        value_name: "BuildLabEx",
        metadata_key: "system.osBuildLabExtended",
    },
    RegistryStringMapping {
        value_name: "EditionID",
        metadata_key: "system.osEdition",
    },
    RegistryStringMapping {
        value_name: "CompositionEditionID",
        metadata_key: "system.osCompositionEdition",
    },
    RegistryStringMapping {
        value_name: "InstallationType",
        metadata_key: "system.osInstallationType",
    },
    RegistryStringMapping {
        value_name: "InstallDate",
        metadata_key: "system.osInstallDateEpoch",
    },
    RegistryStringMapping {
        value_name: "PathName",
        metadata_key: "system.osPath",
    },
    RegistryStringMapping {
        value_name: "SystemRoot",
        metadata_key: "system.systemRoot",
    },
    RegistryStringMapping {
        value_name: "ProductId",
        metadata_key: "system.productId",
    },
    RegistryStringMapping {
        value_name: "RegisteredOwner",
        metadata_key: "system.registeredOwner",
    },
    RegistryStringMapping {
        value_name: "RegisteredOrganization",
        metadata_key: "system.registeredOrganization",
    },
];

pub(super) const WINDOWS_SOFTWARE_OEM_INFORMATION_REGISTRY_VALUES: &[RegistryStringMapping] = &[
    RegistryStringMapping {
        value_name: "Manufacturer",
        metadata_key: "system.oemManufacturer",
    },
    RegistryStringMapping {
        value_name: "Model",
        metadata_key: "system.oemModel",
    },
    RegistryStringMapping {
        value_name: "SupportURL",
        metadata_key: "system.oemSupportUrl",
    },
];
pub(super) fn is_windows_registry_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/windows/system32/config/system")
        || source_id.ends_with("/windows/system32/config/software")
        || source_id.ends_with("/windows/system32/config/sam")
        || source_id.ends_with("/windows/system32/config/security")
        || source_id.ends_with("/config/system")
        || source_id.ends_with("/config/software")
        || source_id.ends_with("/config/sam")
        || source_id.ends_with("/config/security")
}

pub(super) fn registry_identity_metadata_from_byte_source(
    byte_source: &dyn EvidenceByteSource,
    size: u64,
    source_id: &str,
) -> Result<BTreeMap<String, String>, String> {
    if size > REGISTRY_IDENTITY_SOURCE_MAX_BYTES {
        return Err(format!(
            "Registry identity source is too large for metadata extraction: {size} bytes > {REGISTRY_IDENTITY_SOURCE_MAX_BYTES} bytes"
        ));
    }

    if let EvidenceSourceRef::LocalFile { path } = byte_source.source_ref() {
        return registry_identity_metadata_from_hive_path(Path::new(&path), source_id);
    }

    let cache_path = cached_registry_identity_source_path(byte_source, size, source_id)?;
    registry_identity_metadata_from_hive_path(&cache_path, source_id)
}

pub(super) fn cached_registry_identity_source_path(
    byte_source: &dyn EvidenceByteSource,
    size: u64,
    source_id: &str,
) -> Result<PathBuf, String> {
    let source_ref = byte_source.source_ref();
    let cache_key = artifact_source_cache_key(&source_ref, size);
    if let Some(path) = artifact_source_cache_get(&REGISTRY_IDENTITY_SOURCE_CACHE, &cache_key) {
        return Ok(path);
    }

    let cache_dir = std::env::temp_dir().join("core-ffx-registry-identity-cache");
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed to create registry identity cache directory: {e}"))?;
    let cache_path = cache_dir.join(format!(
        "{}{}",
        cache_key,
        registry_identity_cache_suffix(source_id)
    ));

    if cache_path.exists() {
        artifact_source_cache_insert(
            &REGISTRY_IDENTITY_SOURCE_CACHE,
            REGISTRY_IDENTITY_SOURCE_CACHE_MAX_ENTRIES,
            cache_key,
            cache_path.clone(),
        );
        return Ok(cache_path);
    }

    let mut temp = tempfile::Builder::new()
        .prefix("core-ffx-registry-identity-")
        .suffix(registry_identity_cache_suffix(source_id))
        .tempfile_in(&cache_dir)
        .map_err(|e| format!("Failed to create temporary registry identity copy: {e}"))?;
    copy_artifact_source(byte_source, size, source_id, &mut temp, "registry identity")?;
    temp.flush()
        .map_err(|e| format!("Failed to flush temporary registry identity copy: {e}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed to sync temporary registry identity copy: {e}"))?;
    temp.persist(&cache_path).map_err(|e| {
        format!(
            "Failed to persist registry identity cache copy: {}",
            e.error
        )
    })?;

    artifact_source_cache_insert(
        &REGISTRY_IDENTITY_SOURCE_CACHE,
        REGISTRY_IDENTITY_SOURCE_CACHE_MAX_ENTRIES,
        cache_key,
        cache_path.clone(),
    );
    tracing::debug!(
        source_id,
        path = %cache_path.display(),
        "Cached registry identity artifact source"
    );
    Ok(cache_path)
}

fn registry_identity_cache_suffix(source_id: &str) -> &'static str {
    let lower = source_id.to_ascii_lowercase();
    if lower.ends_with("software") {
        ".software.hive"
    } else if lower.ends_with("sam") {
        ".sam.hive"
    } else if lower.ends_with("security") {
        ".security.hive"
    } else {
        ".system.hive"
    }
}

fn registry_identity_metadata_from_hive_path(
    hive_path: &Path,
    source_id: &str,
) -> Result<BTreeMap<String, String>, String> {
    let lower = source_id.replace('\\', "/").to_ascii_lowercase();
    if lower.ends_with("software") {
        registry_software_identity_metadata(hive_path)
    } else if lower.ends_with("sam") {
        registry_sam_identity_metadata(hive_path)
    } else if lower.ends_with("security") {
        registry_security_identity_metadata(hive_path)
    } else {
        registry_system_identity_metadata(hive_path)
    }
}

fn registry_system_identity_metadata(hive_path: &Path) -> Result<BTreeMap<String, String>, String> {
    let hive_path = hive_path.to_path_buf();
    let mut parser = ParserBuilder::from_path(hive_path)
        .build()
        .map_err(|e| format!("Failed to open SYSTEM registry hive: {e}"))?;
    let current_control_set = registry_current_control_set(&mut parser).unwrap_or(1);
    let control_set = format!("ControlSet{current_control_set:03}");
    let mut metadata = BTreeMap::new();

    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Control\\ComputerName\\ComputerName"),
        "ComputerName",
        "system.computerName",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Control\\ComputerName\\ActiveComputerName"),
        "ComputerName",
        "system.activeComputerName",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Services\\Tcpip\\Parameters"),
        "Hostname",
        "system.hostname",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Services\\Tcpip\\Parameters"),
        "Domain",
        "system.domain",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Services\\Tcpip\\Parameters"),
        "NV Hostname",
        "system.networkHostname",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Control\\TimeZoneInformation"),
        "TimeZoneKeyName",
        "system.timeZone",
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Control\\TimeZoneInformation"),
        "StandardName",
        "system.timeZoneStandardName",
    );
    insert_registry_string_values(
        &mut metadata,
        &mut parser,
        &format!("{control_set}\\Control\\SystemInformation"),
        WINDOWS_SYSTEM_INFORMATION_REGISTRY_VALUES,
    );
    metadata.extend(registry_system_tcpip_interface_metadata(
        &mut parser,
        &control_set,
    ));
    metadata.extend(registry_system_driver_service_metadata(
        &mut parser,
        &control_set,
    ));
    metadata.extend(registry_system_mounted_devices_metadata(&mut parser));

    Ok(finalize_registry_identity_metadata(
        metadata,
        "windows.system",
    ))
}

fn registry_software_identity_metadata(
    hive_path: &Path,
) -> Result<BTreeMap<String, String>, String> {
    let hive_path = hive_path.to_path_buf();
    let mut parser = ParserBuilder::from_path(hive_path)
        .build()
        .map_err(|e| format!("Failed to open SOFTWARE registry hive: {e}"))?;
    let current_version = "Microsoft\\Windows NT\\CurrentVersion";
    let mut metadata = BTreeMap::new();

    insert_registry_string_values(
        &mut metadata,
        &mut parser,
        current_version,
        WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES,
    );
    insert_registry_string_value(
        &mut metadata,
        &mut parser,
        "Microsoft\\Cryptography",
        "MachineGuid",
        "system.machineGuid",
    );
    insert_registry_string_values(
        &mut metadata,
        &mut parser,
        "Microsoft\\Windows\\CurrentVersion\\OEMInformation",
        WINDOWS_SOFTWARE_OEM_INFORMATION_REGISTRY_VALUES,
    );
    metadata.extend(registry_software_profile_list_metadata(&mut parser));
    metadata.extend(registry_software_network_list_metadata(&mut parser));

    Ok(finalize_registry_identity_metadata(
        metadata,
        "windows.software",
    ))
}

fn registry_sam_identity_metadata(hive_path: &Path) -> Result<BTreeMap<String, String>, String> {
    let hive_path = hive_path.to_path_buf();
    let mut parser = ParserBuilder::from_path(hive_path)
        .build()
        .map_err(|e| format!("Failed to open SAM registry hive: {e}"))?;
    let account_names = registry_subkey_names(&mut parser, "SAM\\Domains\\Account\\Users\\Names");
    let group_names = registry_subkey_names(&mut parser, "SAM\\Domains\\Builtin\\Aliases\\Names");

    Ok(finalize_registry_identity_metadata(
        registry_sam_account_metadata_from_names(account_names, group_names),
        "windows.sam",
    ))
}

pub(super) fn registry_sam_account_metadata_from_names(
    account_names: Vec<String>,
    group_names: Vec<String>,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();

    if !account_names.is_empty() {
        metadata.insert(
            "system.accountConfigType".to_string(),
            "windows-sam".to_string(),
        );
        metadata.insert(
            "system.localUserCount".to_string(),
            account_names.len().to_string(),
        );
        insert_joined_metadata(&mut metadata, "system.localUsers", &account_names);
        if account_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case("administrator"))
        {
            metadata.insert(
                "system.administratorAccountPresent".to_string(),
                "true".to_string(),
            );
        }
        if account_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case("guest"))
        {
            metadata.insert("system.guestAccountPresent".to_string(), "true".to_string());
        }
    }

    if !group_names.is_empty() {
        metadata
            .entry("system.accountConfigType".to_string())
            .or_insert_with(|| "windows-sam".to_string());
        metadata.insert(
            "system.localGroupCount".to_string(),
            group_names.len().to_string(),
        );
        insert_joined_metadata(&mut metadata, "system.localGroups", &group_names);
        let admin_groups: Vec<String> = group_names
            .iter()
            .filter(|name| is_windows_admin_group(name))
            .cloned()
            .collect();
        insert_joined_metadata(&mut metadata, "system.adminGroups", &admin_groups);
    }

    metadata
}

fn registry_security_identity_metadata(
    hive_path: &Path,
) -> Result<BTreeMap<String, String>, String> {
    let hive_path = hive_path.to_path_buf();
    let mut parser = ParserBuilder::from_path(hive_path)
        .build()
        .map_err(|e| format!("Failed to open SECURITY registry hive: {e}"))?;
    let account_sids = registry_subkey_names(&mut parser, "Policy\\Accounts");
    let secret_names = registry_subkey_names(&mut parser, "Policy\\Secrets");

    Ok(finalize_registry_identity_metadata(
        registry_security_metadata_from_names(account_sids, secret_names),
        "windows.security",
    ))
}

pub(super) fn registry_security_metadata_from_names(
    account_sids: Vec<String>,
    secret_names: Vec<String>,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert("system.securityHivePresent".to_string(), "true".to_string());

    if !account_sids.is_empty() {
        metadata.insert(
            "system.securityAccountSidCount".to_string(),
            account_sids.len().to_string(),
        );
        insert_joined_metadata(&mut metadata, "system.securityAccountSids", &account_sids);
    }

    if !secret_names.is_empty() {
        metadata.insert(
            "system.lsaSecretCount".to_string(),
            secret_names.len().to_string(),
        );
        metadata.insert("system.lsaSecretsPresent".to_string(), "true".to_string());
    }

    metadata
}

fn is_windows_admin_group(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "administrators"
            | "domain admins"
            | "enterprise admins"
            | "account operators"
            | "backup operators"
    )
}

#[derive(Default)]
pub(super) struct WindowsProfileListMetadata {
    sids: Vec<String>,
    names: Vec<String>,
    paths: Vec<String>,
    descriptions: Vec<String>,
}

fn registry_software_profile_list_metadata(
    parser: &mut notatin::parser::Parser,
) -> BTreeMap<String, String> {
    let profile_list_path = "Microsoft\\Windows NT\\CurrentVersion\\ProfileList";
    let Some(mut profile_list_key) = parser.get_key(profile_list_path, false).ok().flatten() else {
        return BTreeMap::new();
    };

    let mut values = WindowsProfileListMetadata::default();
    for profile_key in profile_list_key
        .read_sub_keys(parser)
        .iter()
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
    {
        let profile_key_path = format!("{profile_list_path}\\{}", profile_key.key_name);
        let profile_path = registry_value(parser, &profile_key_path, "ProfileImagePath")
            .and_then(registry_value_text);
        collect_windows_profile_list_metadata(&mut values, &profile_key.key_name, profile_path);
    }

    windows_profile_list_metadata_to_map(values)
}

pub(super) fn collect_windows_profile_list_metadata(
    values: &mut WindowsProfileListMetadata,
    sid: &str,
    profile_path: Option<String>,
) {
    let sid = truncate_metadata_value(sid.trim(), 120);
    if sid.is_empty() {
        return;
    }
    push_unique_limited(&mut values.sids, sid.clone());

    let profile_path = profile_path
        .map(|value| truncate_metadata_value(value.trim(), 240))
        .filter(|value| !value.is_empty());
    if let Some(profile_path) = profile_path {
        push_unique_limited(&mut values.paths, profile_path.clone());
        if let Some(name) = windows_profile_name_from_path(&profile_path) {
            push_unique_limited(&mut values.names, name.clone());
            push_unique_limited(
                &mut values.descriptions,
                truncate_metadata_value(
                    &format!("{name} ({sid}, {profile_path})"),
                    MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
                ),
            );
        } else {
            push_unique_limited(
                &mut values.descriptions,
                truncate_metadata_value(
                    &format!("{sid} ({profile_path})"),
                    MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
                ),
            );
        }
    } else {
        push_unique_limited(&mut values.descriptions, sid);
    }
}

pub(super) fn windows_profile_name_from_path(path: &str) -> Option<String> {
    let name = path
        .trim()
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()?
        .trim();
    (!name.is_empty()).then(|| truncate_metadata_value(name, 120))
}

pub(super) fn windows_profile_list_metadata_to_map(
    values: WindowsProfileListMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.sids.is_empty() {
        return metadata;
    }

    metadata.insert(
        "system.profileCount".to_string(),
        values.sids.len().to_string(),
    );
    insert_joined_metadata(&mut metadata, "system.profileSids", &values.sids);
    insert_joined_metadata(&mut metadata, "system.profileNames", &values.names);
    insert_joined_metadata(&mut metadata, "system.profilePaths", &values.paths);
    insert_joined_metadata(&mut metadata, "system.profiles", &values.descriptions);
    metadata
}

#[derive(Default)]
pub(super) struct WindowsNetworkListMetadata {
    names: Vec<String>,
    categories: Vec<String>,
    descriptions: Vec<String>,
}

fn registry_software_network_list_metadata(
    parser: &mut notatin::parser::Parser,
) -> BTreeMap<String, String> {
    let profiles_path = "Microsoft\\Windows NT\\CurrentVersion\\NetworkList\\Profiles";
    let Some(mut profiles_key) = parser.get_key(profiles_path, false).ok().flatten() else {
        return BTreeMap::new();
    };

    let mut values = WindowsNetworkListMetadata::default();
    for profile_key in profiles_key
        .read_sub_keys(parser)
        .iter()
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
    {
        let profile_path = format!("{profiles_path}\\{}", profile_key.key_name);
        let name =
            registry_value(parser, &profile_path, "ProfileName").and_then(registry_value_text);
        let description =
            registry_value(parser, &profile_path, "Description").and_then(registry_value_text);
        let category = registry_value(parser, &profile_path, "Category")
            .and_then(windows_network_category_name);
        collect_windows_network_list_metadata(&mut values, name, description, category);
    }

    windows_network_list_metadata_to_map(values)
}

pub(super) fn collect_windows_network_list_metadata(
    values: &mut WindowsNetworkListMetadata,
    name: Option<String>,
    description: Option<String>,
    category: Option<String>,
) {
    let name = name
        .map(|value| truncate_metadata_value(value.trim(), 120))
        .filter(|value| !value.is_empty());
    let description = description
        .map(|value| truncate_metadata_value(value.trim(), 160))
        .filter(|value| !value.is_empty());
    let category = category
        .map(|value| truncate_metadata_value(value.trim(), 80))
        .filter(|value| !value.is_empty());

    if let Some(name) = &name {
        push_unique_limited(&mut values.names, name.clone());
    }
    if let Some(category) = &category {
        push_unique_limited(&mut values.categories, category.clone());
    }

    let label = name.or(description);
    if let Some(label) = label {
        let detail = category
            .map(|category| format!("{label} ({category})"))
            .unwrap_or(label);
        push_unique_limited(
            &mut values.descriptions,
            truncate_metadata_value(&detail, MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS),
        );
    }
}

pub(super) fn windows_network_category_name(value: CellValue) -> Option<String> {
    match value {
        CellValue::U32(0) | CellValue::I32(0) => Some("public".to_string()),
        CellValue::U32(1) | CellValue::I32(1) => Some("private".to_string()),
        CellValue::U32(2) | CellValue::I32(2) => Some("domain-authenticated".to_string()),
        CellValue::U32(value) => Some(format!("category-{value}")),
        CellValue::I32(value) => Some(format!("category-{value}")),
        CellValue::String(value) => {
            let value = value.trim();
            (!value.is_empty()).then(|| value.to_string())
        }
        _ => None,
    }
}

pub(super) fn windows_network_list_metadata_to_map(
    values: WindowsNetworkListMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.descriptions.is_empty() {
        return metadata;
    }

    metadata.insert(
        "system.networkProfileCount".to_string(),
        values.descriptions.len().to_string(),
    );
    insert_joined_metadata(&mut metadata, "system.networkProfileNames", &values.names);
    insert_joined_metadata(
        &mut metadata,
        "system.networkProfileCategories",
        &values.categories,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.networkProfiles",
        &values.descriptions,
    );
    metadata
}

#[derive(Default)]
pub(super) struct WindowsMountedDevicesMetadata {
    drive_letters: Vec<String>,
    volume_guids: Vec<String>,
    device_names: Vec<String>,
}

fn registry_system_mounted_devices_metadata(
    parser: &mut notatin::parser::Parser,
) -> BTreeMap<String, String> {
    let Some(key) = parser.get_key("MountedDevices", false).ok().flatten() else {
        return BTreeMap::new();
    };

    let mut values = WindowsMountedDevicesMetadata::default();
    for value in key.value_iter().take(MAX_SYSTEM_IDENTITY_LIST_ITEMS) {
        collect_windows_mounted_device_name(&mut values, &value.detail.value_name());
    }

    windows_mounted_devices_metadata_to_map(values)
}

pub(super) fn collect_windows_mounted_device_name(
    values: &mut WindowsMountedDevicesMetadata,
    name: &str,
) {
    let normalized = name.replace('/', "\\");
    let lower = normalized.to_ascii_lowercase();
    if let Some(drive) = lower
        .strip_prefix("\\dosdevices\\")
        .and_then(|_| normalized.rsplit('\\').next())
        .filter(|value| is_windows_drive_letter(value))
    {
        let drive = drive.to_ascii_uppercase();
        push_unique_limited(&mut values.drive_letters, drive.clone());
        push_unique_limited(&mut values.device_names, format!("drive {drive}"));
        return;
    }

    if let Some(volume) = extract_windows_volume_guid_name(&normalized) {
        push_unique_limited(&mut values.volume_guids, volume.clone());
        push_unique_limited(&mut values.device_names, volume);
    }
}

pub(super) fn is_windows_drive_letter(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
}

pub(super) fn extract_windows_volume_guid_name(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let start = lower.find("volume{")?;
    let remainder = &value[start..];
    let end = remainder.find('}')?;
    let volume = &remainder[..=end];
    (volume.len() > "Volume{}".len()).then(|| truncate_metadata_value(volume, 120))
}

pub(super) fn windows_mounted_devices_metadata_to_map(
    values: WindowsMountedDevicesMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.drive_letters.is_empty() && values.volume_guids.is_empty() {
        return metadata;
    }

    metadata.insert(
        "system.mountedDeviceCount".to_string(),
        values.device_names.len().to_string(),
    );
    insert_joined_metadata(&mut metadata, "system.driveLetters", &values.drive_letters);
    insert_joined_metadata(&mut metadata, "system.volumeGuids", &values.volume_guids);
    insert_joined_metadata(&mut metadata, "system.mountedDevices", &values.device_names);
    metadata
}

#[derive(Default)]
pub(super) struct WindowsDriverServiceMetadata {
    names: Vec<String>,
    image_paths: Vec<String>,
    groups: Vec<String>,
    start_types: Vec<String>,
    descriptions: Vec<String>,
}

fn registry_system_driver_service_metadata(
    parser: &mut notatin::parser::Parser,
    control_set: &str,
) -> BTreeMap<String, String> {
    let services_path = format!("{control_set}\\Services");
    let Some(mut services_key) = parser.get_key(&services_path, false).ok().flatten() else {
        return BTreeMap::new();
    };

    let mut values = WindowsDriverServiceMetadata::default();
    for service_key in services_key
        .read_sub_keys(parser)
        .iter()
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
    {
        let service_path = format!("{services_path}\\{}", service_key.key_name);
        let driver_type = registry_value(parser, &service_path, "Type")
            .and_then(windows_driver_service_type_name);
        let image_path =
            registry_value(parser, &service_path, "ImagePath").and_then(registry_value_text);
        if driver_type.is_none()
            && !image_path
                .as_deref()
                .is_some_and(is_windows_driver_image_path)
        {
            continue;
        }

        let display_name =
            registry_value(parser, &service_path, "DisplayName").and_then(registry_value_text);
        let group = registry_value(parser, &service_path, "Group").and_then(registry_value_text);
        let start_type =
            registry_value(parser, &service_path, "Start").and_then(windows_service_start_name);
        collect_windows_driver_service_metadata(
            &mut values,
            &service_key.key_name,
            display_name,
            image_path,
            group,
            start_type,
            driver_type,
        );
    }

    windows_driver_service_metadata_to_map(values)
}

pub(super) fn collect_windows_driver_service_metadata(
    values: &mut WindowsDriverServiceMetadata,
    service_name: &str,
    display_name: Option<String>,
    image_path: Option<String>,
    group: Option<String>,
    start_type: Option<String>,
    driver_type: Option<String>,
) {
    let service_name = truncate_metadata_value(service_name.trim(), 120);
    if service_name.is_empty() {
        return;
    }
    push_unique_limited(&mut values.names, service_name.clone());

    let image_path = image_path
        .map(|value| normalize_windows_driver_image_path(&value))
        .filter(|value| !value.is_empty());
    if let Some(image_path) = &image_path {
        push_unique_limited(&mut values.image_paths, image_path.clone());
    }

    let group = group
        .map(|value| truncate_metadata_value(value.trim(), 120))
        .filter(|value| !value.is_empty());
    if let Some(group) = &group {
        push_unique_limited(&mut values.groups, group.clone());
    }

    let start_type = start_type
        .map(|value| truncate_metadata_value(value.trim(), 80))
        .filter(|value| !value.is_empty());
    if let Some(start_type) = &start_type {
        push_unique_limited(&mut values.start_types, start_type.clone());
    }

    let label = display_name
        .map(|value| truncate_metadata_value(value.trim(), 120))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| service_name.clone());
    let mut details = Vec::new();
    if let Some(driver_type) = driver_type {
        details.push(driver_type);
    }
    if let Some(start_type) = start_type {
        details.push(format!("start={start_type}"));
    }
    if let Some(group) = group {
        details.push(format!("group={group}"));
    }
    if let Some(image_path) = image_path {
        details.push(format!("image={image_path}"));
    }

    let description = if details.is_empty() {
        label
    } else {
        format!("{label} ({})", details.join("; "))
    };
    push_unique_limited(
        &mut values.descriptions,
        truncate_metadata_value(&description, MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS),
    );
}

pub(super) fn windows_driver_service_type_name(value: CellValue) -> Option<String> {
    let value = registry_value_u32(value)?;
    match value {
        0x1 => Some("kernel-driver".to_string()),
        0x2 => Some("file-system-driver".to_string()),
        _ => None,
    }
}

pub(super) fn windows_service_start_name(value: CellValue) -> Option<String> {
    let value = registry_value_u32(value)?;
    match value {
        0 => Some("boot".to_string()),
        1 => Some("system".to_string()),
        2 => Some("auto".to_string()),
        3 => Some("demand".to_string()),
        4 => Some("disabled".to_string()),
        other => Some(format!("start-{other}")),
    }
}

fn registry_value_u32(value: CellValue) -> Option<u32> {
    match value {
        CellValue::U32(value) => Some(value),
        CellValue::I32(value) => u32::try_from(value).ok(),
        CellValue::U64(value) => u32::try_from(value).ok(),
        CellValue::I64(value) => u32::try_from(value).ok(),
        CellValue::String(value) => {
            let value = value.trim();
            value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .map_or_else(
                    || value.parse::<u32>().ok(),
                    |hex| u32::from_str_radix(hex, 16).ok(),
                )
        }
        _ => None,
    }
}

fn normalize_windows_driver_image_path(value: &str) -> String {
    let normalized = value.trim().replace('/', "\\");
    truncate_metadata_value(&normalized, 180)
}

pub(super) fn is_windows_driver_image_path(value: &str) -> bool {
    value
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".sys"))
}

pub(super) fn windows_driver_service_metadata_to_map(
    values: WindowsDriverServiceMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.names.is_empty() {
        return metadata;
    }

    metadata.insert(
        "system.driverServiceCount".to_string(),
        values.names.len().to_string(),
    );
    insert_joined_metadata(&mut metadata, "system.driverServices", &values.names);
    insert_joined_metadata(
        &mut metadata,
        "system.driverImagePaths",
        &values.image_paths,
    );
    insert_joined_metadata(&mut metadata, "system.driverGroups", &values.groups);
    insert_joined_metadata(
        &mut metadata,
        "system.driverStartTypes",
        &values.start_types,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.driverServiceDetails",
        &values.descriptions,
    );
    metadata
}

fn finalize_registry_identity_metadata(
    mut metadata: BTreeMap<String, String>,
    source: &str,
) -> BTreeMap<String, String> {
    if metadata.is_empty() {
        return metadata;
    }
    metadata.insert("system.identityStatus".to_string(), "parsed".to_string());
    metadata.insert("system.identityHive".to_string(), source.to_string());
    metadata
}

fn registry_current_control_set(parser: &mut notatin::parser::Parser) -> Option<u32> {
    registry_value(parser, "Select", "Current").and_then(|value| match value {
        CellValue::U32(value) => Some(value),
        CellValue::I32(value) => u32::try_from(value).ok(),
        CellValue::String(value) => value.trim().parse::<u32>().ok(),
        _ => None,
    })
}

fn insert_registry_string_value(
    metadata: &mut BTreeMap<String, String>,
    parser: &mut notatin::parser::Parser,
    key_path: &str,
    value_name: &str,
    metadata_key: &str,
) {
    let Some(value) = registry_value(parser, key_path, value_name).and_then(registry_value_text)
    else {
        return;
    };
    insert_trimmed_metadata(metadata, metadata_key, &value);
}

fn insert_registry_string_values(
    metadata: &mut BTreeMap<String, String>,
    parser: &mut notatin::parser::Parser,
    key_path: &str,
    mappings: &[RegistryStringMapping],
) {
    for mapping in mappings {
        insert_registry_string_value(
            metadata,
            parser,
            key_path,
            mapping.value_name,
            mapping.metadata_key,
        );
    }
}

fn registry_value(
    parser: &mut notatin::parser::Parser,
    key_path: &str,
    value_name: &str,
) -> Option<CellValue> {
    let key = parser.get_key(key_path, false).ok().flatten()?;
    key.value_iter().find_map(|value| {
        (value.detail.value_name().eq_ignore_ascii_case(value_name)).then(|| value.get_content().0)
    })
}

fn registry_subkey_names(parser: &mut notatin::parser::Parser, key_path: &str) -> Vec<String> {
    let Some(mut key) = parser.get_key(key_path, false).ok().flatten() else {
        return Vec::new();
    };
    key.read_sub_keys(parser)
        .iter()
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
        .map(|subkey| truncate_metadata_value(&subkey.key_name, 120))
        .collect()
}

pub(super) fn registry_value_text(value: CellValue) -> Option<String> {
    let values = registry_value_texts(value);
    (!values.is_empty()).then(|| values.join("; "))
}

pub(super) fn registry_value_texts(value: CellValue) -> Vec<String> {
    match value {
        CellValue::String(value) => vec![value],
        CellValue::MultiString(values) => values,
        CellValue::U32(value) => vec![value.to_string()],
        CellValue::I32(value) => vec![value.to_string()],
        CellValue::U64(value) => vec![value.to_string()],
        CellValue::I64(value) => vec![value.to_string()],
        _ => Vec::new(),
    }
}

fn registry_value_text_list(
    parser: &mut notatin::parser::Parser,
    key_path: &str,
    value_name: &str,
) -> Vec<String> {
    registry_value(parser, key_path, value_name)
        .map(registry_value_texts)
        .unwrap_or_default()
}

#[derive(Default)]
pub(super) struct WindowsTcpipInterfaceMetadata {
    pub(super) interfaces: Vec<String>,
    pub(super) addresses: Vec<String>,
    pub(super) gateways: Vec<String>,
    pub(super) dns_servers: Vec<String>,
    pub(super) domains: Vec<String>,
    pub(super) dhcp_servers: Vec<String>,
    pub(super) descriptions: Vec<String>,
}

fn registry_system_tcpip_interface_metadata(
    parser: &mut notatin::parser::Parser,
    control_set: &str,
) -> BTreeMap<String, String> {
    let interfaces_path = format!("{control_set}\\Services\\Tcpip\\Parameters\\Interfaces");
    let Some(mut interfaces_key) = parser.get_key(&interfaces_path, false).ok().flatten() else {
        return BTreeMap::new();
    };

    let mut values = WindowsTcpipInterfaceMetadata::default();
    for interface_key in interfaces_key
        .read_sub_keys(parser)
        .iter()
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
    {
        let interface_path = format!("{interfaces_path}\\{}", interface_key.key_name);
        collect_windows_tcpip_interface_metadata(
            parser,
            &interface_path,
            &interface_key.key_name,
            &mut values,
        );
    }

    windows_tcpip_interface_metadata_to_map(values)
}

fn collect_windows_tcpip_interface_metadata(
    parser: &mut notatin::parser::Parser,
    key_path: &str,
    interface_id: &str,
    values: &mut WindowsTcpipInterfaceMetadata,
) {
    push_unique_limited(&mut values.interfaces, interface_id.to_string());

    let mut interface_addresses = Vec::new();
    for value_name in ["IPAddress", "DhcpIPAddress"] {
        for value in registry_value_text_list(parser, key_path, value_name) {
            for address in split_windows_registry_network_list(&value) {
                if is_useful_windows_network_value(&address) {
                    push_unique_limited(&mut values.addresses, address.clone());
                    push_unique_limited(&mut interface_addresses, address);
                }
            }
        }
    }

    let mut interface_gateways = Vec::new();
    for value_name in ["DefaultGateway", "DhcpDefaultGateway"] {
        for value in registry_value_text_list(parser, key_path, value_name) {
            for gateway in split_windows_registry_network_list(&value) {
                if is_useful_windows_network_value(&gateway) {
                    push_unique_limited(&mut values.gateways, gateway.clone());
                    push_unique_limited(&mut interface_gateways, gateway);
                }
            }
        }
    }

    let mut interface_dns = Vec::new();
    for value_name in ["NameServer", "DhcpNameServer"] {
        for value in registry_value_text_list(parser, key_path, value_name) {
            for server in split_windows_registry_network_list(&value) {
                if is_useful_windows_network_value(&server) {
                    push_unique_limited(&mut values.dns_servers, server.clone());
                    push_unique_limited(&mut interface_dns, server);
                }
            }
        }
    }

    for value_name in ["Domain", "DhcpDomain", "SearchList"] {
        for value in registry_value_text_list(parser, key_path, value_name) {
            for domain in split_windows_registry_network_list(&value) {
                if is_useful_windows_network_value(&domain) {
                    push_unique_limited(&mut values.domains, domain);
                }
            }
        }
    }

    for value in registry_value_text_list(parser, key_path, "DhcpServer") {
        for server in split_windows_registry_network_list(&value) {
            if is_useful_windows_network_value(&server) {
                push_unique_limited(&mut values.dhcp_servers, server);
            }
        }
    }

    if !interface_addresses.is_empty()
        || !interface_gateways.is_empty()
        || !interface_dns.is_empty()
    {
        let mut parts = Vec::new();
        if !interface_addresses.is_empty() {
            parts.push(format!("ip={}", interface_addresses.join(",")));
        }
        if !interface_gateways.is_empty() {
            parts.push(format!("gateway={}", interface_gateways.join(",")));
        }
        if !interface_dns.is_empty() {
            parts.push(format!("dns={}", interface_dns.join(",")));
        }
        push_unique_limited(
            &mut values.descriptions,
            truncate_metadata_value(
                &format!("{interface_id} ({})", parts.join("; ")),
                MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
            ),
        );
    }
}

pub(super) fn split_windows_registry_network_list(value: &str) -> Vec<String> {
    value
        .split([';', ',', ' ', '\t', '\r', '\n'])
        .filter_map(|part| {
            let value = part.trim().trim_matches('"').trim_matches('\'');
            (!value.is_empty()).then(|| truncate_metadata_value(value, 120))
        })
        .collect()
}

pub(super) fn is_useful_windows_network_value(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value != "0.0.0.0"
        && value != "::"
        && value != "255.255.255.255"
        && !value.eq_ignore_ascii_case("none")
}

pub(super) fn windows_tcpip_interface_metadata_to_map(
    values: WindowsTcpipInterfaceMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    insert_joined_metadata(
        &mut metadata,
        "system.networkInterfaces",
        &values.interfaces,
    );
    insert_joined_metadata(&mut metadata, "system.ipv4Addresses", &values.addresses);
    insert_joined_metadata(&mut metadata, "system.gateways", &values.gateways);
    insert_joined_metadata(&mut metadata, "system.dnsServers", &values.dns_servers);
    insert_joined_metadata(&mut metadata, "system.networkDomains", &values.domains);
    insert_joined_metadata(&mut metadata, "system.dhcpServers", &values.dhcp_servers);
    insert_joined_metadata(
        &mut metadata,
        "system.networkInterfaceDescriptions",
        &values.descriptions,
    );
    metadata
}
