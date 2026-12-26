// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::linux::{
    parse_iptables_metadata, parse_linux_cpuinfo_metadata, parse_linux_hardware_inventory_metadata,
    parse_linux_locale_metadata, parse_linux_machine_identity_metadata,
    parse_linux_machine_info_metadata, parse_linux_meminfo_metadata,
    parse_linux_network_config_metadata, parse_linux_release_metadata, parse_localtime_metadata,
    parse_mount_table_metadata,
};
use super::macos::{
    parse_macos_disk_management_metadata, parse_macos_firewall_metadata,
    parse_macos_global_preferences_metadata, parse_macos_hardware_identity_metadata,
    parse_macos_install_history_metadata, parse_macos_kernel_extension_metadata,
    parse_macos_local_group_metadata, parse_macos_local_user_metadata,
    parse_macos_network_interfaces_metadata, parse_macos_plist_identity_metadata,
    parse_macos_wifi_metadata,
};
use super::registry::{
    is_windows_registry_identity_source, registry_identity_metadata_from_byte_source,
};
use super::unix_accounts::parse_unix_account_metadata;
use super::windows::{
    parse_windows_firewall_log_metadata, parse_windows_setup_log_metadata,
    parse_windows_wifi_profile_metadata,
};
use super::{
    insert_joined_metadata, insert_trimmed_metadata, push_unique_limited, truncate_metadata_value,
};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{read_range_fully, NormalizedArtifact};
use std::collections::BTreeMap;

const SYSTEM_IDENTITY_SOURCE_MAX_BYTES: u64 = 2 * 1024 * 1024;

pub(super) async fn enrich_system_identity_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    let source_id = source_identity_path(source, artifact);
    if !is_system_identity_source(&source_id) {
        return Ok(());
    }

    // Header strings can be stale, deleted or unrelated to the active
    // control set. Only a structured hive parse can establish identity.
    let hive = is_windows_registry_identity_source(&source_id);
    if hive {
        artifact
            .metadata
            .retain(|key, _| !key.starts_with("system."));
        artifact.confidence = "low".to_string();
    }
    let source = source.clone();
    let metadata_result =
        tauri::async_runtime::spawn_blocking(move || system_identity_metadata_from_source(&source))
            .await
            .map_err(|e| format!("System identity artifact metadata task failed: {e}"))?;

    match metadata_result {
        Ok(metadata) if !metadata.is_empty() => {
            artifact.metadata.extend(metadata);
            artifact.category = "systeminfo".to_string();
            artifact.type_description = "System Identification Artifact".to_string();
            artifact.confidence = "high".to_string();
        }
        Ok(_) if hive => {
            artifact
                .metadata
                .insert("system.identityStatus".into(), "noVerifiedValues".into());
        }
        Ok(_) => {}
        Err(error) => {
            artifact.metadata.insert(
                "system.identityStatus".to_string(),
                "unavailable".to_string(),
            );
            artifact.metadata.insert(
                "system.identityError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    Ok(())
}

fn source_identity_path(source: &HashSourceInput, artifact: &NormalizedArtifact) -> String {
    source
        .entry_path
        .as_deref()
        .or(source.path.as_deref())
        .unwrap_or(&artifact.source_id)
        .replace('\\', "/")
}

pub(super) fn source_input_identity_path(source: &HashSourceInput) -> String {
    source
        .entry_path
        .as_deref()
        .or(source.path.as_deref())
        .or(source.container_path.as_deref())
        .unwrap_or_default()
        .replace('\\', "/")
}

pub(super) fn is_system_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    if source_id.ends_with("/library/preferences/systemconfiguration/preferences.plist")
        || source_id.ends_with("/system/library/coreservices/systemversion.plist")
        || source_id.ends_with("/library/preferences/systemconfiguration/com.apple.boot.plist")
        || source_id.ends_with("/library/preferences/systemconfiguration/networkinterfaces.plist")
        || source_id.ends_with(
            "/library/preferences/systemconfiguration/com.apple.airport.preferences.plist",
        )
        || source_id.ends_with("/library/preferences/com.apple.wifi.known-networks.plist")
        || source_id.ends_with("/library/preferences/com.apple.alf.plist")
        || source_id.ends_with("/library/preferences/.globalpreferences.plist")
        || source_id.ends_with("/library/receipts/installhistory.plist")
        || source_id.ends_with("/var/db/diskmanagement.plist")
        || is_macos_hardware_identity_source(&source_id)
        || is_windows_registry_identity_source(&source_id)
    {
        return true;
    }

    if is_macos_local_user_source(&source_id) || is_macos_local_group_source(&source_id) {
        return true;
    }

    if is_macos_kernel_extension_source(&source_id) {
        return true;
    }

    if is_linux_network_identity_source(&source_id) {
        return true;
    }

    if is_linux_hardware_inventory_source(&source_id) {
        return true;
    }

    if is_unix_account_identity_source(&source_id) {
        return true;
    }

    if is_windows_wifi_profile_source(&source_id) {
        return true;
    }

    if is_command_history_source(&source_id) {
        return true;
    }

    if is_firewall_identity_source(&source_id) {
        return true;
    }

    if is_windows_setup_log_source(&source_id) {
        return true;
    }

    matches!(
        source_id.rsplit('/').next(),
        Some(
            "os-release"
                | "lsb-release"
                | "redhat-release"
                | "debian_version"
                | "machine-id"
                | "machine-info"
                | "hostname"
                | "cpuinfo"
                | "meminfo"
                | "timezone"
                | "localtime"
                | "locale"
                | "fstab"
                | "mtab"
                | "product_uuid"
                | "product_serial"
                | "product_name"
                | "product_version"
                | "product_family"
                | "product_sku"
                | "sys_vendor"
                | "board_asset_tag"
                | "board_serial"
                | "board_name"
                | "board_vendor"
                | "board_version"
                | "bios_version"
                | "bios_vendor"
                | "bios_date"
                | "bios_release"
                | "chassis_asset_tag"
                | "chassis_vendor"
                | "chassis_type"
                | "chassis_serial"
                | "chassis_version"
        )
    )
}

fn is_linux_network_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/etc/network/interfaces")
        || source_id.ends_with("/etc/resolv.conf")
        || source_id.ends_with("/private/etc/resolv.conf")
        || source_id.ends_with("/etc/hosts")
        || source_id.ends_with("/private/etc/hosts")
        || source_id.ends_with("/windows/system32/drivers/etc/hosts")
        || source_id.contains("/etc/networkmanager/system-connections/")
        || source_id.contains("/var/lib/networkmanager/system-connections/")
        || source_id.contains("/etc/sysconfig/network-scripts/ifcfg-")
        || is_systemd_network_config_source(&source_id)
        || (source_id.contains("/etc/netplan/")
            && (source_id.ends_with(".yaml") || source_id.ends_with(".yml")))
}

pub(super) fn is_systemd_network_config_source(source_id: &str) -> bool {
    source_id.contains("/etc/systemd/network/")
        && matches!(
            source_id.rsplit('/').next(),
            Some(name)
                if name.ends_with(".network")
                    || name.ends_with(".netdev")
                    || name.ends_with(".link")
        )
}

fn is_linux_machine_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/var/lib/dbus/machine-id")
        || source_id.ends_with("/etc/machine-info")
        || source_id.ends_with("/etc/default/locale")
}

fn is_linux_hardware_inventory_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    let file_name = source_id.rsplit('/').next().unwrap_or("");
    matches!(
        file_name,
        "dmidecode" | "dmidecode.txt" | "lshw" | "lshw.txt" | "lshw-short.txt"
    ) || source_id.ends_with("/var/log/installer/dmidecode")
}

fn is_unix_account_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/etc/passwd")
        || source_id.ends_with("/private/etc/passwd")
        || source_id.ends_with("/etc/group")
        || source_id.ends_with("/private/etc/group")
        || source_id.ends_with("/etc/shadow")
        || source_id.ends_with("/private/etc/shadow")
        || source_id.ends_with("/etc/gshadow")
        || source_id.ends_with("/private/etc/gshadow")
}

fn is_macos_local_user_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    (source_id.contains("/private/var/db/dslocal/nodes/default/users/")
        || source_id.contains("/var/db/dslocal/nodes/default/users/"))
        && source_id.ends_with(".plist")
}

fn is_macos_local_group_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    (source_id.contains("/private/var/db/dslocal/nodes/default/groups/")
        || source_id.contains("/var/db/dslocal/nodes/default/groups/"))
        && source_id.ends_with(".plist")
}

fn is_macos_hardware_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/ioplatformexpertdevice.plist")
        || source_id.ends_with("/ioregistry.plist")
        || source_id.ends_with("/sphardwaredatatype.plist")
        || source_id.ends_with("/system_profiler.spx")
}

fn is_macos_kernel_extension_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.contains(".kext/contents/info.plist")
}

fn is_windows_wifi_profile_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.contains("/programdata/microsoft/wlansvc/profiles/interfaces/")
        && source_id.ends_with(".xml")
}

fn is_command_history_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/.bash_history")
        || source_id.ends_with("/.zsh_history")
        || source_id.ends_with("/consolehost_history.txt")
}

fn is_firewall_identity_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/library/preferences/com.apple.alf.plist")
        || source_id.ends_with("/etc/sysconfig/iptables")
        || source_id.contains("/etc/iptables/")
        || source_id.ends_with("/windows/system32/logfiles/firewall/pfirewall.log")
}

fn is_windows_setup_log_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    source_id.ends_with("/windows/panther/setupact.log")
        || source_id.ends_with("/windows/panther/setuperr.log")
        || source_id.ends_with("/windows/inf/setupapi.dev.log")
        || source_id.ends_with("/windows/inf/setupapi.app.log")
        || source_id.contains("/windows/system32/sysprep/panther/setupact.log")
        || source_id.contains("/windows/system32/sysprep/panther/setuperr.log")
}

fn system_identity_metadata_from_source(
    source: &HashSourceInput,
) -> Result<BTreeMap<String, String>, String> {
    let byte_source = open_hash_source(source)?;
    let source_ref = byte_source.source_ref();
    let source_id = source_ref.display_id();
    let size = byte_source.len().map_err(|e| e.to_string())?;
    if is_windows_registry_identity_source(&source_id) {
        return registry_identity_metadata_from_byte_source(byte_source.as_ref(), size, &source_id);
    }

    if size > SYSTEM_IDENTITY_SOURCE_MAX_BYTES {
        return Err(format!(
            "System identity source is too large for metadata extraction: {size} bytes > {SYSTEM_IDENTITY_SOURCE_MAX_BYTES} bytes"
        ));
    }

    let read_size = usize::try_from(size)
        .map_err(|_| format!("System identity source size does not fit in memory: {size}"))?;
    let data = if read_size > 0 {
        read_range_fully(byte_source.as_ref(), 0, read_size).map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };

    Ok(system_identity_metadata_from_bytes(&source_id, &data))
}

pub(super) fn system_identity_metadata_from_bytes(
    source_id: &str,
    data: &[u8],
) -> BTreeMap<String, String> {
    let normalized = source_id.replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or("");
    let text = String::from_utf8_lossy(data);
    let mut metadata = BTreeMap::new();

    metadata.insert("system.identitySource".to_string(), normalized);
    if is_linux_machine_identity_source(&lower) {
        metadata.extend(parse_linux_machine_identity_metadata(&lower, &text));
    }
    if is_linux_network_identity_source(&lower) {
        metadata.extend(parse_linux_network_config_metadata(&lower, &text));
    }
    if is_linux_hardware_inventory_source(&lower) {
        metadata.extend(parse_linux_hardware_inventory_metadata(&lower, &text));
    }
    if is_unix_account_identity_source(&lower) {
        metadata.extend(parse_unix_account_metadata(&lower, &text));
    }
    if is_macos_local_user_source(&lower) {
        metadata.extend(parse_macos_local_user_metadata(data));
    }
    if is_macos_local_group_source(&lower) {
        metadata.extend(parse_macos_local_group_metadata(data));
    }
    if is_macos_hardware_identity_source(&lower) {
        metadata.extend(parse_macos_hardware_identity_metadata(data));
    }
    if is_macos_kernel_extension_source(&lower) {
        metadata.extend(parse_macos_kernel_extension_metadata(data));
    }
    if is_windows_wifi_profile_source(&lower) {
        metadata.extend(parse_windows_wifi_profile_metadata(&text));
    }
    if is_command_history_source(&lower) {
        metadata.extend(parse_command_history_metadata(&lower, &text));
    }
    if is_firewall_identity_source(&lower) {
        metadata.extend(parse_firewall_metadata(&lower, data, &text));
    }
    if is_windows_setup_log_source(&lower) {
        metadata.extend(parse_windows_setup_log_metadata(&lower, &text));
    }

    match file_name {
        "os-release" | "lsb-release" => {
            metadata.extend(parse_linux_release_metadata(&text));
        }
        "redhat-release" | "debian_version" => {
            let value = text.trim();
            if !value.is_empty() {
                metadata.insert(
                    "system.osVersion".to_string(),
                    truncate_metadata_value(value, 180),
                );
            }
        }
        "machine-id" => {
            insert_trimmed_metadata(&mut metadata, "system.machineId", &text);
        }
        "machine-info" => {
            metadata.extend(parse_linux_machine_info_metadata(&text));
        }
        "hostname" => {
            insert_trimmed_metadata(&mut metadata, "system.hostname", &text);
        }
        "cpuinfo" => {
            metadata.extend(parse_linux_cpuinfo_metadata(&text));
        }
        "meminfo" => {
            metadata.extend(parse_linux_meminfo_metadata(&text));
        }
        "timezone" => {
            insert_trimmed_metadata(&mut metadata, "system.timeZone", &text);
        }
        "localtime" => {
            metadata.extend(parse_localtime_metadata(data, &text));
        }
        "locale" => {
            metadata.extend(parse_linux_locale_metadata(&text));
        }
        "fstab" | "mtab" => {
            metadata.extend(parse_mount_table_metadata(&text));
        }
        "product_uuid" => {
            insert_trimmed_metadata(&mut metadata, "system.hardwareUuid", &text);
            insert_trimmed_metadata(&mut metadata, "system.uuid", &text);
        }
        "product_serial" => {
            insert_trimmed_metadata(&mut metadata, "system.serialNumber", &text);
        }
        "product_name" => {
            insert_trimmed_metadata(&mut metadata, "system.model", &text);
        }
        "product_version" => {
            insert_trimmed_metadata(&mut metadata, "system.productVersion", &text);
        }
        "product_family" => {
            insert_trimmed_metadata(&mut metadata, "system.family", &text);
        }
        "product_sku" => {
            insert_trimmed_metadata(&mut metadata, "system.sku", &text);
            insert_trimmed_metadata(&mut metadata, "system.productSku", &text);
        }
        "sys_vendor" => {
            insert_trimmed_metadata(&mut metadata, "system.manufacturer", &text);
        }
        "board_asset_tag" => {
            insert_trimmed_metadata(&mut metadata, "system.boardAssetTag", &text);
        }
        "board_serial" => {
            insert_trimmed_metadata(&mut metadata, "system.boardSerial", &text);
            insert_trimmed_metadata(&mut metadata, "system.boardSerialNumber", &text);
        }
        "board_name" => {
            insert_trimmed_metadata(&mut metadata, "system.boardName", &text);
        }
        "board_vendor" => {
            insert_trimmed_metadata(&mut metadata, "system.boardVendor", &text);
        }
        "board_version" => {
            insert_trimmed_metadata(&mut metadata, "system.boardVersion", &text);
        }
        "bios_version" => {
            insert_trimmed_metadata(&mut metadata, "system.biosVersion", &text);
        }
        "bios_vendor" => {
            insert_trimmed_metadata(&mut metadata, "system.biosVendor", &text);
        }
        "bios_date" => {
            insert_trimmed_metadata(&mut metadata, "system.biosDate", &text);
        }
        "bios_release" => {
            insert_trimmed_metadata(&mut metadata, "system.biosRelease", &text);
        }
        "chassis_asset_tag" => {
            insert_trimmed_metadata(&mut metadata, "system.chassisAssetTag", &text);
        }
        "chassis_vendor" => {
            insert_trimmed_metadata(&mut metadata, "system.chassisVendor", &text);
        }
        "chassis_type" => {
            insert_trimmed_metadata(&mut metadata, "system.chassisType", &text);
        }
        "chassis_serial" => {
            insert_trimmed_metadata(&mut metadata, "system.chassisSerial", &text);
        }
        "chassis_version" => {
            insert_trimmed_metadata(&mut metadata, "system.chassisVersion", &text);
        }
        "networkinterfaces.plist" => {
            metadata.extend(parse_macos_network_interfaces_metadata(data));
        }
        "com.apple.airport.preferences.plist" | "com.apple.wifi.known-networks.plist" => {
            metadata.extend(parse_macos_wifi_metadata(data));
        }
        "com.apple.alf.plist" => {
            metadata.extend(parse_macos_firewall_metadata(data));
        }
        ".globalpreferences.plist" => {
            metadata.extend(parse_macos_global_preferences_metadata(data));
        }
        "installhistory.plist" => {
            metadata.extend(parse_macos_install_history_metadata(data));
        }
        "diskmanagement.plist" => {
            metadata.extend(parse_macos_disk_management_metadata(data));
        }
        "systemversion.plist" | "preferences.plist" | "com.apple.boot.plist" => {
            metadata.extend(parse_macos_plist_identity_metadata(data));
        }
        _ => {}
    }

    if metadata.len() == 1 {
        metadata.clear();
    } else {
        metadata.insert("system.identityStatus".to_string(), "parsed".to_string());
    }

    metadata
}

#[derive(Default)]
struct CommandHistoryMetadata {
    command_count: usize,
    command_names: Vec<String>,
    network_command_count: usize,
    privileged_command_count: usize,
    file_transfer_command_count: usize,
}

fn parse_command_history_metadata(source_id: &str, text: &str) -> BTreeMap<String, String> {
    let history_type = if source_id.ends_with("/consolehost_history.txt") {
        "powershell"
    } else if source_id.ends_with("/.zsh_history") {
        "zsh"
    } else {
        "bash"
    };
    let mut values = CommandHistoryMetadata::default();

    for line in text.lines() {
        let Some(command) = normalized_history_command(line, history_type) else {
            continue;
        };
        values.command_count = values.command_count.saturating_add(1);
        collect_command_history_summary(command, &mut values);
    }

    let mut metadata = BTreeMap::new();
    metadata.insert(
        "activity.commandHistoryType".to_string(),
        history_type.to_string(),
    );
    if values.command_count > 0 {
        metadata.insert(
            "activity.commandCount".to_string(),
            values.command_count.to_string(),
        );
    }
    if values.network_command_count > 0 {
        metadata.insert(
            "activity.networkCommandCount".to_string(),
            values.network_command_count.to_string(),
        );
    }
    if values.privileged_command_count > 0 {
        metadata.insert(
            "activity.privilegedCommandCount".to_string(),
            values.privileged_command_count.to_string(),
        );
    }
    if values.file_transfer_command_count > 0 {
        metadata.insert(
            "activity.fileTransferCommandCount".to_string(),
            values.file_transfer_command_count.to_string(),
        );
    }
    insert_joined_metadata(
        &mut metadata,
        "activity.commandNames",
        &values.command_names,
    );
    metadata
}

fn normalized_history_command<'a>(line: &'a str, history_type: &str) -> Option<&'a str> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if history_type == "zsh" && line.starts_with(": ") {
        return line.split_once(';').map(|(_, command)| command.trim());
    }
    Some(line)
}

fn collect_command_history_summary(command: &str, values: &mut CommandHistoryMetadata) {
    let Some(command_name) = command_history_command_name(command) else {
        return;
    };
    let command_name_lower = command_name.to_ascii_lowercase();
    push_unique_limited(
        &mut values.command_names,
        truncate_metadata_value(&command_name, 80),
    );

    if matches!(command_name_lower.as_str(), "sudo" | "su" | "runas") {
        values.privileged_command_count = values.privileged_command_count.saturating_add(1);
    }
    if is_network_command(&command_name_lower) {
        values.network_command_count = values.network_command_count.saturating_add(1);
    }
    if is_file_transfer_command(&command_name_lower) {
        values.file_transfer_command_count = values.file_transfer_command_count.saturating_add(1);
    }
}

fn command_history_command_name(command: &str) -> Option<String> {
    let mut first = command
        .split_whitespace()
        .next()?
        .trim_matches(|c| matches!(c, '"' | '\'' | '&' | ';' | '(' | ')'));
    if first.is_empty() {
        return None;
    }
    if let Some(last) = first.rsplit(['/', '\\']).next() {
        first = last;
    }
    (!first.is_empty()).then(|| first.to_string())
}

fn is_network_command(command_name: &str) -> bool {
    matches!(
        command_name,
        "ssh"
            | "scp"
            | "sftp"
            | "curl"
            | "wget"
            | "nc"
            | "ncat"
            | "netcat"
            | "ftp"
            | "rsync"
            | "invoke-webrequest"
            | "iwr"
            | "invoke-restmethod"
            | "irm"
    )
}

fn is_file_transfer_command(command_name: &str) -> bool {
    matches!(
        command_name,
        "scp"
            | "sftp"
            | "curl"
            | "wget"
            | "ftp"
            | "rsync"
            | "invoke-webrequest"
            | "iwr"
            | "invoke-restmethod"
            | "irm"
    )
}

fn parse_firewall_metadata(source_id: &str, _data: &[u8], text: &str) -> BTreeMap<String, String> {
    if source_id.ends_with("/etc/sysconfig/iptables") || source_id.contains("/etc/iptables/") {
        return parse_iptables_metadata(text);
    }
    if source_id.ends_with("/windows/system32/logfiles/firewall/pfirewall.log") {
        return parse_windows_firewall_log_metadata(text);
    }
    BTreeMap::new()
}
