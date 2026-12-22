// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::unix_accounts::is_unix_admin_group;
use super::{
    insert_joined_metadata, push_unique_limited, truncate_metadata_value,
    MAX_ARTIFACT_METADATA_VALUE_CHARS, MAX_SYSTEM_IDENTITY_LIST_ITEMS,
    MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS, UNIX_REGULAR_USER_MAX_UID,
};
use std::collections::BTreeMap;

const MACOS_REGULAR_USER_MIN_UID: u32 = 500;

pub(super) fn parse_macos_local_user_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let plist::Value::Dictionary(dict) = value else {
        return metadata;
    };

    let record_names = plist_dict_string_array(&dict, "name").unwrap_or_default();
    let Some(account_name) = record_names.first().cloned() else {
        return metadata;
    };

    metadata.insert(
        "system.accountConfigType".to_string(),
        "macos-dslocal-user".to_string(),
    );
    metadata.insert("system.localUserCount".to_string(), "1".to_string());
    metadata.insert(
        "system.localUsers".to_string(),
        truncate_metadata_value(&account_name, 120),
    );

    if let Some(uid) = plist_dict_first_string(&dict, "uid") {
        metadata.insert("system.userUidRange".to_string(), uid.clone());
        if macos_uid_is_regular(&uid) {
            metadata.insert("system.regularUserCount".to_string(), "1".to_string());
            metadata.insert(
                "system.regularUsers".to_string(),
                describe_macos_local_user(
                    &account_name,
                    plist_dict_first_string(&dict, "realname"),
                ),
            );
        }
    }
    if let Some(gid) = plist_dict_first_string(&dict, "gid") {
        metadata.insert("system.primaryGroupId".to_string(), gid);
    }
    if let Some(home) = plist_dict_first_string(&dict, "home") {
        metadata.insert("system.homeDirectories".to_string(), home);
    }
    if let Some(shell) = plist_dict_first_string(&dict, "shell") {
        if !shell.ends_with("/false") && !shell.ends_with("/nologin") {
            metadata.insert("system.loginUserCount".to_string(), "1".to_string());
            metadata.insert(
                "system.loginUsers".to_string(),
                describe_macos_local_user(
                    &account_name,
                    plist_dict_first_string(&dict, "realname"),
                ),
            );
        }
        metadata.insert("system.loginShells".to_string(), shell);
    }
    if let Some(real_name) = plist_dict_first_string(&dict, "realname") {
        metadata.insert(
            "system.userDisplayNames".to_string(),
            truncate_metadata_value(&real_name, 120),
        );
    }
    if let Some(uuid) = plist_dict_first_string(&dict, "generateduid") {
        metadata.insert("system.userGeneratedUids".to_string(), uuid);
    }
    if account_name == "root" {
        metadata.insert("system.rootAccountPresent".to_string(), "true".to_string());
    }

    metadata
}

pub(super) fn parse_macos_local_group_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let plist::Value::Dictionary(dict) = value else {
        return metadata;
    };

    let names = plist_dict_string_array(&dict, "name").unwrap_or_default();
    let Some(group_name) = names.first().cloned() else {
        return metadata;
    };

    metadata.insert(
        "system.accountConfigType".to_string(),
        "macos-dslocal-group".to_string(),
    );
    metadata.insert("system.localGroupCount".to_string(), "1".to_string());

    let group_description = if let Some(gid) = plist_dict_first_string(&dict, "gid") {
        format!(
            "{}:gid={}",
            truncate_metadata_value(&group_name, 120),
            truncate_metadata_value(&gid, 40)
        )
    } else {
        truncate_metadata_value(&group_name, 120)
    };
    metadata.insert("system.localGroups".to_string(), group_description);

    let users = plist_dict_string_array(&dict, "users").unwrap_or_default();
    if !users.is_empty() {
        let users = users
            .into_iter()
            .map(|user| truncate_metadata_value(&user, 120))
            .collect::<Vec<_>>()
            .join(",");
        metadata.insert(
            "system.groupMembers".to_string(),
            format!("{}={}", truncate_metadata_value(&group_name, 120), users),
        );
        if is_unix_admin_group(&group_name) {
            metadata.insert(
                "system.adminGroups".to_string(),
                format!(
                    "{}:members={}",
                    truncate_metadata_value(&group_name, 120),
                    metadata
                        .get("system.groupMembers")
                        .and_then(|value| value.split_once('=').map(|(_, members)| members))
                        .unwrap_or("")
                ),
            );
        }
    } else if is_unix_admin_group(&group_name) {
        metadata.insert(
            "system.adminGroups".to_string(),
            truncate_metadata_value(&group_name, 120),
        );
    }

    if let Some(generated_uids) = plist_dict_string_array(&dict, "groupmembers") {
        metadata.insert(
            "system.groupGeneratedUids".to_string(),
            truncate_metadata_value(
                &generated_uids
                    .into_iter()
                    .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
                    .collect::<Vec<_>>()
                    .join("; "),
                MAX_ARTIFACT_METADATA_VALUE_CHARS,
            ),
        );
    }

    metadata
}

pub(super) fn parse_macos_plist_identity_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };

    insert_plist_string(&mut metadata, &value, "ProductName", "system.osName");
    insert_plist_string(&mut metadata, &value, "ProductVersion", "system.osVersion");
    insert_plist_string(
        &mut metadata,
        &value,
        "ProductBuildVersion",
        "system.osBuild",
    );
    insert_plist_string(&mut metadata, &value, "ComputerName", "system.computerName");
    insert_plist_string(&mut metadata, &value, "HostName", "system.hostname");
    insert_plist_string(
        &mut metadata,
        &value,
        "LocalHostName",
        "system.localHostname",
    );
    insert_plist_string(&mut metadata, &value, "HardwareUUID", "system.hardwareUuid");
    insert_plist_string(
        &mut metadata,
        &value,
        "IOPlatformUUID",
        "system.hardwareUuid",
    );
    insert_plist_string(&mut metadata, &value, "SerialNumber", "system.serialNumber");

    metadata
}

pub(super) fn parse_macos_hardware_identity_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = parse_macos_plist_identity_metadata(data);
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };

    insert_plist_string(
        &mut metadata,
        &value,
        "IOPlatformSerialNumber",
        "system.serialNumber",
    );
    insert_plist_string(
        &mut metadata,
        &value,
        "serial_number",
        "system.serialNumber",
    );
    insert_plist_string(
        &mut metadata,
        &value,
        "machine_model",
        "system.modelIdentifier",
    );
    insert_plist_string(&mut metadata, &value, "machine_name", "system.model");
    insert_plist_string(
        &mut metadata,
        &value,
        "platform_UUID",
        "system.hardwareUuid",
    );
    insert_plist_string(
        &mut metadata,
        &value,
        "boot_rom_version",
        "system.bootRomVersion",
    );
    insert_plist_string(
        &mut metadata,
        &value,
        "smc_version_system",
        "system.smcVersion",
    );
    insert_plist_string(&mut metadata, &value, "cpu_type", "system.cpuType");
    insert_plist_string(
        &mut metadata,
        &value,
        "current_processor_speed",
        "system.cpuSpeed",
    );

    metadata
}

#[derive(Default)]
struct MacosKernelExtensionMetadata {
    identifiers: Vec<String>,
    names: Vec<String>,
    versions: Vec<String>,
    personality_names: Vec<String>,
    classes: Vec<String>,
    provider_classes: Vec<String>,
    matches: Vec<String>,
    libraries: Vec<String>,
}

pub(super) fn parse_macos_kernel_extension_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return BTreeMap::new();
    };
    let plist::Value::Dictionary(dict) = value else {
        return BTreeMap::new();
    };

    let mut values = MacosKernelExtensionMetadata::default();
    collect_macos_kernel_extension_bundle_metadata(&dict, &mut values);
    if let Some(plist::Value::Dictionary(personalities)) = dict.get("IOKitPersonalities") {
        collect_macos_kernel_extension_personalities(personalities, &mut values);
    }
    if let Some(plist::Value::Dictionary(libraries)) = dict.get("OSBundleLibraries") {
        collect_macos_kernel_extension_libraries(libraries, &mut values);
    }

    macos_kernel_extension_metadata_to_map(values)
}

fn collect_macos_kernel_extension_bundle_metadata(
    dict: &plist::Dictionary,
    values: &mut MacosKernelExtensionMetadata,
) {
    for key in ["CFBundleIdentifier", "OSBundleIdentifier"] {
        if let Some(value) = plist_dict_scalar_string(dict, key) {
            push_unique_limited(
                &mut values.identifiers,
                truncate_metadata_value(&value, 180),
            );
        }
    }
    for key in ["CFBundleName", "CFBundleDisplayName", "IOClass"] {
        if let Some(value) = plist_dict_scalar_string(dict, key) {
            push_unique_limited(&mut values.names, truncate_metadata_value(&value, 120));
        }
    }
    for key in ["CFBundleVersion", "CFBundleShortVersionString"] {
        if let Some(value) = plist_dict_scalar_string(dict, key) {
            push_unique_limited(&mut values.versions, truncate_metadata_value(&value, 80));
        }
    }
}

fn collect_macos_kernel_extension_personalities(
    personalities: &plist::Dictionary,
    values: &mut MacosKernelExtensionMetadata,
) {
    for (personality_name, personality) in personalities.iter().take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
    {
        let plist::Value::Dictionary(personality) = personality else {
            continue;
        };
        let personality_name = truncate_metadata_value(personality_name, 120);
        push_unique_limited(&mut values.personality_names, personality_name.clone());

        let class = first_plist_dict_scalar_string(personality, &["IOClass", "CFBundleIdentifier"]);
        let provider = first_plist_dict_scalar_string(personality, &["IOProviderClass"]);
        let match_value = first_plist_dict_scalar_string(
            personality,
            &["IONameMatch", "IOProviderMergeProperties"],
        );
        if let Some(class) = &class {
            push_unique_limited(&mut values.classes, class.clone());
        }
        if let Some(provider) = &provider {
            push_unique_limited(&mut values.provider_classes, provider.clone());
        }
        if let Some(match_value) = &match_value {
            push_unique_limited(&mut values.matches, match_value.clone());
        }

        let mut parts = Vec::new();
        if let Some(class) = class {
            parts.push(format!("class={class}"));
        }
        if let Some(provider) = provider {
            parts.push(format!("provider={provider}"));
        }
        if let Some(match_value) = match_value {
            parts.push(format!("match={match_value}"));
        }
        if !parts.is_empty() {
            push_unique_limited(
                &mut values.names,
                truncate_metadata_value(
                    &format!("{personality_name} ({})", parts.join("; ")),
                    MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
                ),
            );
        }
    }
}

fn collect_macos_kernel_extension_libraries(
    libraries: &plist::Dictionary,
    values: &mut MacosKernelExtensionMetadata,
) {
    for (library, version) in libraries.iter().take(MAX_SYSTEM_IDENTITY_LIST_ITEMS) {
        let version = match version {
            plist::Value::String(value) => Some(value.as_str()),
            _ => None,
        };
        let description = version.map_or_else(
            || library.to_string(),
            |version| format!("{library}>={version}"),
        );
        push_unique_limited(
            &mut values.libraries,
            truncate_metadata_value(&description, 180),
        );
    }
}

fn macos_kernel_extension_metadata_to_map(
    values: MacosKernelExtensionMetadata,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.identifiers.is_empty()
        && values.personality_names.is_empty()
        && values.libraries.is_empty()
    {
        return metadata;
    }

    metadata.insert(
        "system.kernelExtensionConfigType".to_string(),
        "macos-kext".to_string(),
    );
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionIdentifiers",
        &values.identifiers,
    );
    insert_joined_metadata(&mut metadata, "system.kernelExtensionNames", &values.names);
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionVersions",
        &values.versions,
    );
    if !values.personality_names.is_empty() {
        metadata.insert(
            "system.kernelExtensionPersonalityCount".to_string(),
            values.personality_names.len().to_string(),
        );
    }
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionPersonalities",
        &values.personality_names,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionClasses",
        &values.classes,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionProviderClasses",
        &values.provider_classes,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionMatches",
        &values.matches,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.kernelExtensionLibraries",
        &values.libraries,
    );
    metadata
}

pub(super) fn parse_macos_network_interfaces_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let Some(interfaces) = find_plist_array(&value, "Interfaces") else {
        return metadata;
    };

    let mut descriptions = Vec::new();
    let mut mac_addresses = Vec::new();
    for interface in interfaces.iter().take(MAX_SYSTEM_IDENTITY_LIST_ITEMS) {
        let plist::Value::Dictionary(interface) = interface else {
            continue;
        };
        let bsd_name = plist_dict_string(interface, "BSD Name");
        let interface_type = plist_dict_string(interface, "SCNetworkInterfaceType")
            .or_else(|| plist_dict_string(interface, "SCNetworkInterfaceSubType"));
        let display_name = interface
            .get("SCNetworkInterfaceInfo")
            .and_then(|value| match value {
                plist::Value::Dictionary(info) => plist_dict_string(info, "UserDefinedName"),
                _ => None,
            });
        let mac_address = interface
            .get("IOMACAddress")
            .and_then(plist_data_mac_address);

        if let Some(mac_address) = &mac_address {
            push_unique_limited(&mut mac_addresses, mac_address.clone());
        }
        let Some(description) = describe_macos_network_interface(
            bsd_name,
            display_name,
            interface_type,
            mac_address.as_deref(),
        ) else {
            continue;
        };
        push_unique_limited(&mut descriptions, description);
    }

    if !descriptions.is_empty() {
        metadata.insert(
            "system.networkInterfaceCount".to_string(),
            descriptions.len().to_string(),
        );
        metadata.insert(
            "system.networkInterfaces".to_string(),
            truncate_metadata_value(&descriptions.join("; "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }
    if let Some(primary) = mac_addresses.first() {
        metadata.insert("system.primaryMacAddress".to_string(), primary.clone());
    }
    if !mac_addresses.is_empty() {
        metadata.insert(
            "system.macAddresses".to_string(),
            truncate_metadata_value(&mac_addresses.join("; "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }

    metadata
}

#[derive(Default)]
struct MacosWifiMetadata {
    ssids: Vec<String>,
    security_types: Vec<String>,
    auto_join_ssids: Vec<String>,
    last_connected: Vec<String>,
}

pub(super) fn parse_macos_wifi_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let mut values = MacosWifiMetadata::default();

    collect_macos_wifi_metadata(&value, &mut values);

    if !values.ssids.is_empty() {
        metadata.insert(
            "system.wifiKnownNetworkCount".to_string(),
            values.ssids.len().to_string(),
        );
    }
    insert_joined_metadata(&mut metadata, "system.wifiSsids", &values.ssids);
    insert_joined_metadata(
        &mut metadata,
        "system.wifiSecurityTypes",
        &values.security_types,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.wifiAutoJoinSsids",
        &values.auto_join_ssids,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.wifiLastConnected",
        &values.last_connected,
    );
    metadata
}

fn collect_macos_wifi_metadata(value: &plist::Value, values: &mut MacosWifiMetadata) {
    match value {
        plist::Value::Dictionary(dict) => {
            collect_macos_wifi_network_dict(dict, values);
            for child in dict.values() {
                collect_macos_wifi_metadata(child, values);
            }
        }
        plist::Value::Array(items) => {
            for child in items {
                collect_macos_wifi_metadata(child, values);
            }
        }
        _ => {}
    }
}

fn collect_macos_wifi_network_dict(dict: &plist::Dictionary, values: &mut MacosWifiMetadata) {
    let Some(ssid) = macos_wifi_ssid(dict) else {
        return;
    };
    push_unique_limited(&mut values.ssids, ssid.clone());

    for key in [
        "SecurityType",
        "Security",
        "AuthType",
        "EncryptionType",
        "SupportedSecurityTypes",
    ] {
        if let Some(value) = plist_dict_string(dict, key) {
            push_unique_limited(&mut values.security_types, value.to_string());
        } else if let Some(list) = plist_dict_string_array(dict, key) {
            for value in list {
                push_unique_limited(&mut values.security_types, value);
            }
        }
    }

    if plist_dict_bool(dict, "AutoJoin").or_else(|| plist_dict_bool(dict, "AutoLogin"))
        == Some(true)
    {
        push_unique_limited(&mut values.auto_join_ssids, ssid.clone());
    }

    for key in ["LastConnected", "LastAutoJoined", "LastJoined"] {
        if let Some(date) = plist_dict_date(dict, key) {
            push_unique_limited(&mut values.last_connected, format!("{ssid}={date}"));
            break;
        }
    }
}

fn macos_wifi_ssid(dict: &plist::Dictionary) -> Option<String> {
    for key in ["SSIDString", "SSID_STR", "SSID", "name"] {
        if let Some(value) = plist_dict_string(dict, key) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(truncate_metadata_value(value, 120));
            }
        }
    }
    for key in ["SSID", "SSIDData"] {
        if let Some(value) = dict.get(key).and_then(plist_data_utf8_string) {
            return Some(truncate_metadata_value(&value, 120));
        }
    }
    None
}

fn plist_dict_bool(dict: &plist::Dictionary, key: &str) -> Option<bool> {
    match dict.get(key)? {
        plist::Value::Boolean(value) => Some(*value),
        _ => None,
    }
}

fn plist_data_utf8_string(value: &plist::Value) -> Option<String> {
    let plist::Value::Data(data) = value else {
        return None;
    };
    let value = std::str::from_utf8(data).ok()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub(super) fn parse_macos_firewall_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let plist::Value::Dictionary(dict) = value else {
        return metadata;
    };

    metadata.insert(
        "system.firewallConfigType".to_string(),
        "macos-alf".to_string(),
    );
    insert_plist_integer_metadata(
        &mut metadata,
        &dict,
        "globalstate",
        "system.firewallGlobalState",
    );
    insert_plist_bool_metadata(
        &mut metadata,
        &dict,
        "stealthenabled",
        "system.firewallStealthEnabled",
    );
    insert_plist_bool_metadata(
        &mut metadata,
        &dict,
        "allowsignedenabled",
        "system.firewallAllowSignedEnabled",
    );
    insert_plist_bool_metadata(
        &mut metadata,
        &dict,
        "loggingenabled",
        "system.firewallLoggingEnabled",
    );
    if let Some(apps) = plist_dict_array_len(&dict, "applications") {
        metadata.insert(
            "system.firewallApplicationRuleCount".to_string(),
            apps.to_string(),
        );
    }
    metadata
}

fn insert_plist_bool_metadata(
    metadata: &mut BTreeMap<String, String>,
    dict: &plist::Dictionary,
    plist_key: &str,
    metadata_key: &str,
) {
    if let Some(value) = plist_dict_bool(dict, plist_key) {
        metadata.insert(metadata_key.to_string(), value.to_string());
    }
}

fn insert_plist_integer_metadata(
    metadata: &mut BTreeMap<String, String>,
    dict: &plist::Dictionary,
    plist_key: &str,
    metadata_key: &str,
) {
    if let Some(value) = plist_dict_integer(dict, plist_key) {
        metadata.insert(metadata_key.to_string(), value.to_string());
    }
}

fn plist_dict_integer(dict: &plist::Dictionary, key: &str) -> Option<i64> {
    let plist::Value::Integer(value) = dict.get(key)? else {
        return None;
    };
    value.as_signed()
}

fn plist_dict_array_len(dict: &plist::Dictionary, key: &str) -> Option<usize> {
    let plist::Value::Array(values) = dict.get(key)? else {
        return None;
    };
    Some(values.len())
}

pub(super) fn parse_macos_global_preferences_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };

    insert_plist_string(&mut metadata, &value, "AppleLocale", "system.locale");
    insert_plist_string(&mut metadata, &value, "AppleCountry", "system.country");
    insert_plist_string(
        &mut metadata,
        &value,
        "AppleMeasurementUnits",
        "system.measurementUnits",
    );
    insert_plist_string(
        &mut metadata,
        &value,
        "AppleTemperatureUnit",
        "system.temperatureUnit",
    );
    if let Some(languages) = find_plist_string_array(&value, "AppleLanguages") {
        metadata.insert(
            "system.languages".to_string(),
            truncate_metadata_value(&languages.join(", "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }

    metadata
}

pub(super) fn parse_macos_install_history_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let plist::Value::Array(entries) = value else {
        return metadata;
    };

    let mut install_count = 0usize;
    let mut latest_install = None;
    for entry in entries.iter().take(MAX_SYSTEM_IDENTITY_LIST_ITEMS) {
        let plist::Value::Dictionary(dict) = entry else {
            continue;
        };
        install_count = install_count.saturating_add(1);
        latest_install = Some(dict);
    }

    if install_count > 0 {
        metadata.insert(
            "system.installHistoryCount".to_string(),
            install_count.to_string(),
        );
    }
    let Some(latest_install) = latest_install else {
        return metadata;
    };
    if let Some(value) = plist_dict_string(latest_install, "displayName") {
        metadata.insert(
            "system.latestInstallName".to_string(),
            truncate_metadata_value(value, MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }
    if let Some(value) = plist_dict_string(latest_install, "displayVersion") {
        metadata.insert(
            "system.latestInstallVersion".to_string(),
            truncate_metadata_value(value, MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }
    if let Some(value) = plist_dict_date(latest_install, "date") {
        metadata.insert("system.latestInstallDate".to_string(), value);
    }
    if let Some(values) = plist_dict_string_array(latest_install, "packageIdentifiers") {
        metadata.insert(
            "system.latestInstallPackages".to_string(),
            truncate_metadata_value(&values.join(", "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }

    metadata
}

#[derive(Default)]
struct MacosDiskManagementMetadata {
    volume_names: Vec<String>,
    volume_uuids: Vec<String>,
    disk_identifiers: Vec<String>,
    filesystems: Vec<String>,
    mount_points: Vec<String>,
    descriptions: Vec<String>,
    total_size_bytes: u64,
}

pub(super) fn parse_macos_disk_management_metadata(data: &[u8]) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let Ok(value) = plist::from_bytes::<plist::Value>(data) else {
        return metadata;
    };
    let mut values = MacosDiskManagementMetadata::default();

    collect_macos_disk_management_metadata(&value, &mut values);

    if !values.descriptions.is_empty() {
        metadata.insert(
            "system.volumeCount".to_string(),
            values.descriptions.len().to_string(),
        );
    }
    if values.total_size_bytes > 0 {
        metadata.insert(
            "system.totalVolumeBytes".to_string(),
            values.total_size_bytes.to_string(),
        );
    }
    insert_joined_metadata(&mut metadata, "system.volumeNames", &values.volume_names);
    insert_joined_metadata(&mut metadata, "system.volumeUuids", &values.volume_uuids);
    insert_joined_metadata(
        &mut metadata,
        "system.diskIdentifiers",
        &values.disk_identifiers,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.volumeFilesystems",
        &values.filesystems,
    );
    insert_joined_metadata(&mut metadata, "system.volumeMounts", &values.mount_points);
    insert_joined_metadata(&mut metadata, "system.volumes", &values.descriptions);

    metadata
}

fn collect_macos_disk_management_metadata(
    value: &plist::Value,
    values: &mut MacosDiskManagementMetadata,
) {
    match value {
        plist::Value::Dictionary(dict) => {
            collect_macos_disk_management_dict(dict, values);
            for child in dict.values() {
                collect_macos_disk_management_metadata(child, values);
            }
        }
        plist::Value::Array(items) => {
            for child in items {
                collect_macos_disk_management_metadata(child, values);
            }
        }
        _ => {}
    }
}

fn collect_macos_disk_management_dict(
    dict: &plist::Dictionary,
    values: &mut MacosDiskManagementMetadata,
) {
    let bsd_name = first_plist_dict_scalar_string(
        dict,
        &["BSD Name", "BSDName", "DeviceIdentifier", "DAMediaBSDName"],
    );
    let uuid = first_plist_dict_scalar_string(dict, &["VolumeUUID", "DAVolumeUUID"]);
    let filesystem = first_plist_dict_scalar_string(
        dict,
        &[
            "FilesystemName",
            "FilesystemType",
            "DAVolumeKind",
            "Content",
            "DAMediaContent",
        ],
    );
    let mount_point = first_plist_dict_scalar_string(dict, &["MountPoint", "DAVolumePath", "Path"]);
    let size = first_plist_dict_scalar_string(dict, &["Size", "VolumeSize", "DAMediaSize"]);

    if bsd_name.is_none()
        && uuid.is_none()
        && filesystem.is_none()
        && mount_point.is_none()
        && size.is_none()
    {
        return;
    }

    let name = first_plist_dict_scalar_string(dict, &["VolumeName", "DAVolumeName", "Name"]);
    if let Some(name) = &name {
        push_unique_limited(&mut values.volume_names, name.clone());
    }
    if let Some(uuid) = &uuid {
        push_unique_limited(&mut values.volume_uuids, uuid.clone());
    }
    if let Some(bsd_name) = &bsd_name {
        push_unique_limited(&mut values.disk_identifiers, bsd_name.clone());
    }
    if let Some(filesystem) = &filesystem {
        push_unique_limited(&mut values.filesystems, filesystem.clone());
    }
    if let Some(mount_point) = &mount_point {
        push_unique_limited(&mut values.mount_points, mount_point.clone());
    }
    if let Some(size) = &size {
        if let Ok(size) = size.parse::<u64>() {
            values.total_size_bytes = values.total_size_bytes.saturating_add(size);
        }
    }

    if let Some(description) =
        macos_disk_description(name, bsd_name, uuid, filesystem, mount_point, size)
    {
        push_unique_limited(&mut values.descriptions, description);
    }
}

fn macos_disk_description(
    name: Option<String>,
    bsd_name: Option<String>,
    uuid: Option<String>,
    filesystem: Option<String>,
    mount_point: Option<String>,
    size: Option<String>,
) -> Option<String> {
    let label = name.or_else(|| bsd_name.clone()).or_else(|| uuid.clone())?;
    let mut parts = Vec::new();
    if let Some(bsd_name) = bsd_name {
        if bsd_name != label {
            parts.push(bsd_name);
        }
    }
    if let Some(filesystem) = filesystem {
        parts.push(filesystem);
    }
    if let Some(mount_point) = mount_point {
        parts.push(format!("mounted={mount_point}"));
    }
    if let Some(uuid) = uuid {
        if uuid != label {
            parts.push(format!("uuid={uuid}"));
        }
    }
    if let Some(size) = size {
        parts.push(format!("size={size}"));
    }

    let value = if parts.is_empty() {
        label
    } else {
        format!("{label} ({})", parts.join(", "))
    };
    Some(truncate_metadata_value(
        &value,
        MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
    ))
}

fn first_plist_dict_scalar_string(dict: &plist::Dictionary, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| plist_dict_scalar_string(dict, key))
        .map(|value| truncate_metadata_value(&value, 120))
}

fn plist_dict_scalar_string(dict: &plist::Dictionary, key: &str) -> Option<String> {
    match dict.get(key)? {
        plist::Value::String(value) => {
            let value = value.trim();
            (!value.is_empty()).then(|| value.to_string())
        }
        plist::Value::Integer(value) => value.as_signed().map(|value| value.to_string()),
        plist::Value::Boolean(value) => Some(value.to_string()),
        _ => None,
    }
}

fn describe_macos_network_interface(
    bsd_name: Option<&str>,
    display_name: Option<&str>,
    interface_type: Option<&str>,
    mac_address: Option<&str>,
) -> Option<String> {
    let name = bsd_name.or(display_name)?;
    let mut parts = Vec::new();
    if let Some(display_name) = display_name.filter(|value| Some(*value) != bsd_name) {
        parts.push(display_name.to_string());
    }
    if let Some(interface_type) = interface_type {
        parts.push(interface_type.to_string());
    }
    if let Some(mac_address) = mac_address {
        parts.push(mac_address.to_string());
    }

    if parts.is_empty() {
        Some(name.to_string())
    } else {
        Some(format!("{} ({})", name, parts.join(", ")))
    }
}

fn insert_plist_string(
    metadata: &mut BTreeMap<String, String>,
    value: &plist::Value,
    plist_key: &str,
    metadata_key: &str,
) {
    if metadata.contains_key(metadata_key) {
        return;
    }
    if let Some(found) = find_plist_string(value, plist_key) {
        metadata.insert(
            metadata_key.to_string(),
            truncate_metadata_value(found, MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }
}

fn find_plist_string<'a>(value: &'a plist::Value, key: &str) -> Option<&'a str> {
    match value {
        plist::Value::Dictionary(dict) => {
            if let Some(value) = dict.get(key).and_then(plist::Value::as_string) {
                return Some(value);
            }
            dict.values()
                .find_map(|value| find_plist_string(value, key))
        }
        plist::Value::Array(values) => values
            .iter()
            .find_map(|value| find_plist_string(value, key)),
        _ => None,
    }
}

fn find_plist_string_array(value: &plist::Value, key: &str) -> Option<Vec<String>> {
    match value {
        plist::Value::Dictionary(dict) => {
            if let Some(values) = plist_dict_string_array(dict, key) {
                return Some(values);
            }
            dict.values()
                .find_map(|value| find_plist_string_array(value, key))
        }
        plist::Value::Array(values) => values
            .iter()
            .find_map(|value| find_plist_string_array(value, key)),
        _ => None,
    }
}

fn find_plist_array<'a>(value: &'a plist::Value, key: &str) -> Option<&'a Vec<plist::Value>> {
    match value {
        plist::Value::Dictionary(dict) => {
            if let Some(plist::Value::Array(value)) = dict.get(key) {
                return Some(value);
            }
            dict.values().find_map(|value| find_plist_array(value, key))
        }
        plist::Value::Array(values) => values.iter().find_map(|value| find_plist_array(value, key)),
        _ => None,
    }
}

fn plist_dict_string<'a>(dict: &'a plist::Dictionary, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(plist::Value::as_string)
}

fn plist_dict_string_array(dict: &plist::Dictionary, key: &str) -> Option<Vec<String>> {
    let plist::Value::Array(values) = dict.get(key)? else {
        return None;
    };
    let strings: Vec<String> = values
        .iter()
        .filter_map(plist::Value::as_string)
        .map(ToString::to_string)
        .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
        .collect();
    (!strings.is_empty()).then_some(strings)
}

fn plist_dict_first_string(dict: &plist::Dictionary, key: &str) -> Option<String> {
    plist_dict_string_array(dict, key)
        .and_then(|values| values.into_iter().next())
        .or_else(|| plist_dict_string(dict, key).map(ToString::to_string))
        .map(|value| truncate_metadata_value(&value, 180))
}

fn macos_uid_is_regular(uid: &str) -> bool {
    uid.parse::<u32>()
        .map(|uid| (MACOS_REGULAR_USER_MIN_UID..=UNIX_REGULAR_USER_MAX_UID).contains(&uid))
        .unwrap_or(false)
}

fn describe_macos_local_user(account_name: &str, real_name: Option<String>) -> String {
    let account_name = truncate_metadata_value(account_name, 120);
    match real_name.filter(|value| value != &account_name) {
        Some(real_name) => format!(
            "{} ({})",
            account_name,
            truncate_metadata_value(&real_name, 120)
        ),
        None => account_name,
    }
}

fn plist_dict_date(dict: &plist::Dictionary, key: &str) -> Option<String> {
    let plist::Value::Date(value) = dict.get(key)? else {
        return None;
    };
    Some(value.to_xml_format())
}

fn plist_data_mac_address(value: &plist::Value) -> Option<String> {
    let plist::Value::Data(data) = value else {
        return None;
    };
    format_mac_address(data)
}

fn format_mac_address(data: &[u8]) -> Option<String> {
    if data.len() != 6 {
        return None;
    }
    Some(
        data.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}
