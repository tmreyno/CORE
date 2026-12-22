// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::identity::is_systemd_network_config_source;
use super::{
    insert_joined_metadata, insert_trimmed_metadata, parse_key_value_lines, push_unique_limited,
    truncate_metadata_value, MAX_ARTIFACT_METADATA_VALUE_CHARS, MAX_SYSTEM_IDENTITY_LIST_ITEMS,
    MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
};
use std::collections::BTreeMap;

pub(super) fn parse_linux_release_metadata(text: &str) -> BTreeMap<String, String> {
    let values = parse_key_value_lines(text);
    let mut metadata = BTreeMap::new();

    if let Some(value) = values.get("NAME") {
        metadata.insert("system.osName".to_string(), value.clone());
    }
    if let Some(value) = values
        .get("VERSION_ID")
        .or_else(|| values.get("DISTRIB_RELEASE"))
    {
        metadata.insert("system.osVersion".to_string(), value.clone());
    }
    if let Some(value) = values
        .get("VERSION")
        .or_else(|| values.get("DISTRIB_DESCRIPTION"))
    {
        metadata.insert("system.osVersionDetail".to_string(), value.clone());
    }
    if let Some(value) = values.get("ID") {
        metadata.insert("system.osId".to_string(), value.clone());
    }
    if let Some(value) = values.get("PRETTY_NAME") {
        metadata.insert("system.osPrettyName".to_string(), value.clone());
    }

    metadata
}

pub(super) fn parse_linux_machine_identity_metadata(
    source_id: &str,
    text: &str,
) -> BTreeMap<String, String> {
    if source_id.ends_with("/var/lib/dbus/machine-id") {
        let mut metadata = BTreeMap::new();
        insert_trimmed_metadata(&mut metadata, "system.machineId", text);
        metadata.insert(
            "system.machineIdSource".to_string(),
            "dbus-machine-id".to_string(),
        );
        return metadata;
    }
    if source_id.ends_with("/etc/machine-info") {
        return parse_linux_machine_info_metadata(text);
    }
    if source_id.ends_with("/etc/default/locale") {
        return parse_linux_locale_metadata(text);
    }
    BTreeMap::new()
}

pub(super) fn parse_linux_machine_info_metadata(text: &str) -> BTreeMap<String, String> {
    let values = parse_key_value_lines(text);
    let mut metadata = BTreeMap::new();

    if let Some(value) = values.get("PRETTY_HOSTNAME") {
        metadata.insert("system.prettyHostname".to_string(), value.clone());
    }
    if let Some(value) = values.get("ICON_NAME") {
        metadata.insert("system.iconName".to_string(), value.clone());
    }
    if let Some(value) = values.get("CHASSIS") {
        metadata.insert("system.chassis".to_string(), value.clone());
    }
    if let Some(value) = values.get("DEPLOYMENT") {
        metadata.insert("system.deployment".to_string(), value.clone());
    }
    if let Some(value) = values.get("LOCATION") {
        metadata.insert("system.location".to_string(), value.clone());
    }

    metadata
}

#[derive(Default)]
struct LinuxCpuInfoMetadata {
    processor_count: usize,
    core_counts: Vec<String>,
    model_names: Vec<String>,
    vendors: Vec<String>,
    architectures: Vec<String>,
    hardware: Vec<String>,
    features: Vec<String>,
}

pub(super) fn parse_linux_cpuinfo_metadata(text: &str) -> BTreeMap<String, String> {
    let mut values = LinuxCpuInfoMetadata::default();

    for raw_line in text.lines() {
        let Some((key, value)) = raw_line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = truncate_metadata_value(value.trim(), 180);
        if value.is_empty() {
            continue;
        }

        match key {
            "processor" => {
                values.processor_count = values.processor_count.saturating_add(1);
            }
            "model name" | "Processor" => {
                push_unique_limited(&mut values.model_names, value);
            }
            "vendor_id" | "CPU implementer" => {
                push_unique_limited(&mut values.vendors, value);
            }
            "cpu cores" => {
                push_unique_limited(&mut values.core_counts, value);
            }
            "Architecture" | "CPU architecture" => {
                push_unique_limited(&mut values.architectures, value);
            }
            "Hardware" => {
                push_unique_limited(&mut values.hardware, value);
            }
            "flags" | "Features" => {
                collect_limited_cpu_features(&value, &mut values.features);
            }
            _ => {}
        }
    }

    linux_cpuinfo_metadata_to_map(values)
}

fn collect_limited_cpu_features(value: &str, features: &mut Vec<String>) {
    for feature in value.split_whitespace() {
        if features.len() >= MAX_SYSTEM_IDENTITY_LIST_ITEMS {
            break;
        }
        let feature = feature.trim();
        if !feature.is_empty() {
            push_unique_limited(features, truncate_metadata_value(feature, 40));
        }
    }
}

fn linux_cpuinfo_metadata_to_map(values: LinuxCpuInfoMetadata) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    if values.processor_count > 0 {
        metadata.insert(
            "system.cpuLogicalProcessorCount".to_string(),
            values.processor_count.to_string(),
        );
    }
    insert_joined_metadata(&mut metadata, "system.cpuModels", &values.model_names);
    insert_joined_metadata(&mut metadata, "system.cpuVendors", &values.vendors);
    insert_joined_metadata(&mut metadata, "system.cpuCoreCounts", &values.core_counts);
    insert_joined_metadata(
        &mut metadata,
        "system.cpuArchitectures",
        &values.architectures,
    );
    insert_joined_metadata(&mut metadata, "system.cpuHardware", &values.hardware);
    insert_joined_metadata(&mut metadata, "system.cpuFeatures", &values.features);
    if !metadata.is_empty() {
        metadata.insert(
            "system.hardwareInventorySource".to_string(),
            "linux-cpuinfo".to_string(),
        );
    }
    metadata
}

pub(super) fn parse_linux_meminfo_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    for raw_line in text.lines() {
        let Some((key, value)) = raw_line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key != "MemTotal" {
            continue;
        }
        if let Some(kib) = value
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<u64>().ok())
        {
            metadata.insert("system.memoryTotalKiB".to_string(), kib.to_string());
            metadata.insert(
                "system.memoryTotalBytes".to_string(),
                kib.saturating_mul(1024).to_string(),
            );
        }
        break;
    }
    if !metadata.is_empty() {
        metadata.insert(
            "system.hardwareInventorySource".to_string(),
            "linux-meminfo".to_string(),
        );
    }
    metadata
}

pub(super) fn parse_linux_locale_metadata(text: &str) -> BTreeMap<String, String> {
    let values = parse_key_value_lines(text);
    let mut metadata = BTreeMap::new();

    if let Some(value) = values.get("LANG") {
        metadata.insert("system.locale".to_string(), value.clone());
    }
    if let Some(value) = values.get("LANGUAGE") {
        metadata.insert("system.language".to_string(), value.clone());
    }
    if let Some(value) = values.get("LC_TIME") {
        metadata.insert("system.localeTime".to_string(), value.clone());
    }
    if let Some(value) = values.get("LC_NUMERIC") {
        metadata.insert("system.localeNumeric".to_string(), value.clone());
    }

    metadata
}

pub(super) fn parse_linux_hardware_inventory_metadata(
    source_id: &str,
    text: &str,
) -> BTreeMap<String, String> {
    if source_id
        .rsplit('/')
        .next()
        .is_some_and(|name| matches!(name, "lshw" | "lshw.txt" | "lshw-short.txt"))
    {
        return parse_lshw_text_metadata(text);
    }

    parse_dmidecode_metadata(text)
}

fn parse_dmidecode_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let mut section = "";

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !raw_line.starts_with(char::is_whitespace) && trimmed.ends_with("Information") {
            section = trimmed;
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let value = normalize_linux_hardware_value(value);
        if value.is_empty() {
            continue;
        }

        match (section, key.trim()) {
            ("System Information", "Manufacturer") => {
                metadata.insert("system.manufacturer".to_string(), value);
            }
            ("System Information", "Product Name") => {
                metadata.insert("system.model".to_string(), value);
            }
            ("System Information", "Version") => {
                metadata.insert("system.productVersion".to_string(), value);
            }
            ("System Information", "Serial Number") => {
                metadata.insert("system.serialNumber".to_string(), value);
            }
            ("System Information", "UUID") => {
                metadata.insert("system.hardwareUuid".to_string(), value);
            }
            ("System Information", "SKU Number") => {
                metadata.insert("system.sku".to_string(), value);
            }
            ("System Information", "Family") => {
                metadata.insert("system.family".to_string(), value);
            }
            ("Base Board Information", "Manufacturer") => {
                metadata.insert("system.boardVendor".to_string(), value);
            }
            ("Base Board Information", "Product Name") => {
                metadata.insert("system.boardName".to_string(), value);
            }
            ("Base Board Information", "Version") => {
                metadata.insert("system.boardVersion".to_string(), value);
            }
            ("Base Board Information", "Serial Number") => {
                metadata.insert("system.boardSerial".to_string(), value);
            }
            ("Base Board Information", "Asset Tag") => {
                metadata.insert("system.boardAssetTag".to_string(), value);
            }
            ("BIOS Information", "Vendor") => {
                metadata.insert("system.biosVendor".to_string(), value);
            }
            ("BIOS Information", "Version") => {
                metadata.insert("system.biosVersion".to_string(), value);
            }
            ("BIOS Information", "Release Date") => {
                metadata.insert("system.biosDate".to_string(), value);
            }
            ("Chassis Information", "Manufacturer") => {
                metadata.insert("system.chassisVendor".to_string(), value);
            }
            ("Chassis Information", "Type") => {
                metadata.insert("system.chassisType".to_string(), value);
            }
            ("Chassis Information", "Serial Number") => {
                metadata.insert("system.chassisSerial".to_string(), value);
            }
            ("Chassis Information", "Asset Tag") => {
                metadata.insert("system.chassisAssetTag".to_string(), value);
            }
            ("Chassis Information", "Version") => {
                metadata.insert("system.chassisVersion".to_string(), value);
            }
            _ => {}
        }
    }

    if !metadata.is_empty() {
        metadata.insert(
            "system.hardwareInventorySource".to_string(),
            "dmidecode".to_string(),
        );
    }
    metadata
}

fn parse_lshw_text_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let mut section = "system";

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("*-") {
            section = trimmed
                .trim_start_matches("*-")
                .split_whitespace()
                .next()
                .unwrap_or("");
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let value = normalize_linux_hardware_value(value);
        if value.is_empty() {
            continue;
        }

        match (section, key.trim()) {
            ("system", "vendor") => {
                metadata.insert("system.manufacturer".to_string(), value);
            }
            ("system", "product") => {
                metadata.insert("system.model".to_string(), value);
            }
            ("system", "version") => {
                metadata.insert("system.productVersion".to_string(), value);
            }
            ("system", "serial") => {
                metadata.insert("system.serialNumber".to_string(), value);
            }
            ("core", "vendor") => {
                metadata.insert("system.boardVendor".to_string(), value);
            }
            ("core", "product") => {
                metadata.insert("system.boardName".to_string(), value);
            }
            ("core", "version") => {
                metadata.insert("system.boardVersion".to_string(), value);
            }
            ("core", "serial") => {
                metadata.insert("system.boardSerial".to_string(), value);
            }
            ("firmware", "vendor") => {
                metadata.insert("system.biosVendor".to_string(), value);
            }
            ("firmware", "version") => {
                metadata.insert("system.biosVersion".to_string(), value);
            }
            ("firmware", "date") => {
                metadata.insert("system.biosDate".to_string(), value);
            }
            _ => {}
        }
    }

    if !metadata.is_empty() {
        metadata.insert(
            "system.hardwareInventorySource".to_string(),
            "lshw".to_string(),
        );
    }
    metadata
}

fn normalize_linux_hardware_value(value: &str) -> String {
    let value = value.trim().trim_matches('"').trim_matches('\'').trim();
    if value.is_empty()
        || matches!(
            value.to_ascii_lowercase().as_str(),
            "not specified"
                | "not available"
                | "to be filled by o.e.m."
                | "to be filled by oem"
                | "none"
                | "unknown"
        )
    {
        return String::new();
    }
    truncate_metadata_value(value, 180)
}

pub(super) fn parse_localtime_metadata(data: &[u8], text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let trimmed = text.trim();
    if !data.starts_with(b"TZif") {
        if let Some(zone) = trimmed
            .split("/zoneinfo/")
            .nth(1)
            .or_else(|| trimmed.strip_prefix("zoneinfo/"))
            .filter(|value| !value.is_empty())
        {
            metadata.insert(
                "system.timeZone".to_string(),
                truncate_metadata_value(zone.trim_matches('/'), 180),
            );
        }
        return metadata;
    }

    metadata.insert("system.timeZoneFormat".to_string(), "TZif".to_string());
    if let Some(version) = data.get(4).copied().filter(|byte| *byte != 0) {
        metadata.insert(
            "system.timeZoneFileVersion".to_string(),
            (version as char).to_string(),
        );
    }
    if let Some(posix_rule) = tzif_posix_rule(data) {
        metadata.insert("system.timeZoneRule".to_string(), posix_rule);
    }
    let abbreviations = tzif_abbreviations(data);
    insert_joined_metadata(
        &mut metadata,
        "system.timeZoneAbbreviations",
        &abbreviations,
    );

    metadata
}

fn tzif_posix_rule(data: &[u8]) -> Option<String> {
    data.get(4)
        .copied()
        .filter(|byte| *byte == b'2' || *byte == b'3' || *byte == b'4')?;
    let last_newline = data.iter().rposition(|byte| *byte == b'\n')?;
    let previous_newline = data[..last_newline]
        .iter()
        .rposition(|byte| *byte == b'\n')?;
    let value = std::str::from_utf8(&data[previous_newline + 1..last_newline])
        .ok()?
        .trim();
    (!value.is_empty() && value.chars().all(|ch| ch.is_ascii_graphic()))
        .then(|| truncate_metadata_value(value, MAX_ARTIFACT_METADATA_VALUE_CHARS))
}

#[derive(Clone, Copy)]
struct TzifCounts {
    ttisgmt_count: usize,
    ttisstd_count: usize,
    leap_count: usize,
    time_count: usize,
    type_count: usize,
    char_count: usize,
}

fn tzif_abbreviations(data: &[u8]) -> Vec<String> {
    let Some(counts) = tzif_counts(data, 20) else {
        return Vec::new();
    };
    let mut offset = 44usize;
    let first_block = tzif_block_len(counts, 4);
    let mut char_offset = tzif_char_offset(offset, counts, 4);
    let mut char_len = counts.char_count;

    if matches!(data.get(4), Some(b'2' | b'3' | b'4')) {
        offset = offset.saturating_add(first_block);
        if offset + 44 <= data.len() && data.get(offset..offset + 4) == Some(b"TZif") {
            if let Some(counts) = tzif_counts(data, offset + 20) {
                char_offset = tzif_char_offset(offset + 44, counts, 8);
                char_len = counts.char_count;
            }
        }
    }

    let Some(char_offset) = char_offset else {
        return Vec::new();
    };
    let Some(end) = char_offset.checked_add(char_len) else {
        return Vec::new();
    };
    let Some(bytes) = data.get(char_offset..end) else {
        return Vec::new();
    };

    let mut abbreviations = Vec::new();
    for part in bytes.split(|byte| *byte == 0) {
        let Ok(value) = std::str::from_utf8(part) else {
            continue;
        };
        let value = value.trim();
        if value.len() >= 2
            && value.len() <= 12
            && value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-'))
        {
            push_unique_limited(&mut abbreviations, value.to_string());
        }
    }
    abbreviations
}

fn tzif_counts(data: &[u8], offset: usize) -> Option<TzifCounts> {
    Some(TzifCounts {
        ttisgmt_count: read_be_u32_usize(data, offset)?,
        ttisstd_count: read_be_u32_usize(data, offset + 4)?,
        leap_count: read_be_u32_usize(data, offset + 8)?,
        time_count: read_be_u32_usize(data, offset + 12)?,
        type_count: read_be_u32_usize(data, offset + 16)?,
        char_count: read_be_u32_usize(data, offset + 20)?,
    })
}

fn read_be_u32_usize(data: &[u8], offset: usize) -> Option<usize> {
    let bytes: [u8; 4] = data.get(offset..offset + 4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(bytes)).ok()
}

fn tzif_transition_block_len(time_count: usize, time_size: usize) -> usize {
    time_count.saturating_mul(time_size)
}

fn tzif_char_offset(offset: usize, counts: TzifCounts, time_size: usize) -> Option<usize> {
    offset
        .checked_add(tzif_transition_block_len(counts.time_count, time_size))
        .and_then(|value| value.checked_add(counts.time_count))
        .and_then(|value| value.checked_add(counts.type_count.checked_mul(6)?))
}

fn tzif_block_len(counts: TzifCounts, time_size: usize) -> usize {
    tzif_char_offset(0, counts, time_size)
        .unwrap_or(usize::MAX)
        .saturating_add(counts.char_count)
        .saturating_add(
            counts
                .leap_count
                .saturating_mul(time_size.saturating_add(4)),
        )
        .saturating_add(counts.ttisstd_count)
        .saturating_add(counts.ttisgmt_count)
}

pub(super) fn parse_mount_table_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let mut descriptions = Vec::new();
    let mut root_device = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        let device = decode_mount_field(fields[0]);
        let mount_point = decode_mount_field(fields[1]);
        let fs_type = fields[2].to_string();
        if mount_point == "/" && root_device.is_none() {
            root_device = Some(device.clone());
        }
        let options = fields.get(3).copied().unwrap_or("-");
        push_unique_limited(
            &mut descriptions,
            truncate_metadata_value(
                &format!("{device} on {mount_point} ({fs_type}, {options})"),
                MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
            ),
        );
    }

    if let Some(root_device) = root_device {
        metadata.insert("system.rootDevice".to_string(), root_device);
    }
    if !descriptions.is_empty() {
        metadata.insert(
            "system.mountCount".to_string(),
            descriptions.len().to_string(),
        );
        metadata.insert(
            "system.mounts".to_string(),
            truncate_metadata_value(&descriptions.join("; "), MAX_ARTIFACT_METADATA_VALUE_CHARS),
        );
    }

    metadata
}

fn decode_mount_field(value: &str) -> String {
    value
        .replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

#[derive(Default)]
struct LinuxNetworkMetadata {
    interfaces: Vec<String>,
    addresses: Vec<String>,
    gateways: Vec<String>,
    dns_servers: Vec<String>,
    methods: Vec<String>,
    search_domains: Vec<String>,
    host_aliases: Vec<String>,
    connection_ids: Vec<String>,
    connection_uuids: Vec<String>,
    mac_addresses: Vec<String>,
    wifi_ssids: Vec<String>,
}

pub(super) fn parse_linux_network_config_metadata(
    source_id: &str,
    text: &str,
) -> BTreeMap<String, String> {
    let mut values = LinuxNetworkMetadata::default();
    let config_type = if source_id.ends_with("/etc/network/interfaces") {
        parse_debian_interfaces_metadata(text, &mut values);
        "debian-interfaces"
    } else if source_id.ends_with("/etc/resolv.conf") {
        parse_resolv_conf_metadata(text, &mut values);
        "resolver"
    } else if source_id.ends_with("/etc/hosts")
        || source_id.ends_with("/windows/system32/drivers/etc/hosts")
    {
        parse_hosts_metadata(text, &mut values);
        "hosts"
    } else if source_id.contains("/etc/sysconfig/network-scripts/ifcfg-") {
        parse_ifcfg_metadata(source_id, text, &mut values);
        "ifcfg"
    } else if source_id.contains("/etc/networkmanager/system-connections/")
        || source_id.contains("/var/lib/networkmanager/system-connections/")
    {
        parse_network_manager_metadata(text, &mut values);
        "networkmanager"
    } else if is_systemd_network_config_source(source_id) {
        parse_systemd_network_metadata(text, &mut values);
        "systemd-networkd"
    } else {
        parse_netplan_metadata(text, &mut values);
        "netplan"
    };

    let mut metadata = BTreeMap::new();
    metadata.insert(
        "system.networkConfigType".to_string(),
        config_type.to_string(),
    );
    insert_joined_metadata(
        &mut metadata,
        "system.networkInterfaces",
        &values.interfaces,
    );
    insert_joined_metadata(&mut metadata, "system.ipv4Addresses", &values.addresses);
    insert_joined_metadata(&mut metadata, "system.gateways", &values.gateways);
    insert_joined_metadata(&mut metadata, "system.dnsServers", &values.dns_servers);
    insert_joined_metadata(&mut metadata, "system.networkMethods", &values.methods);
    insert_joined_metadata(
        &mut metadata,
        "system.dnsSearchDomains",
        &values.search_domains,
    );
    insert_joined_metadata(&mut metadata, "system.hostAliases", &values.host_aliases);
    insert_joined_metadata(
        &mut metadata,
        "system.connectionIds",
        &values.connection_ids,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.connectionUuids",
        &values.connection_uuids,
    );
    insert_joined_metadata(&mut metadata, "system.macAddresses", &values.mac_addresses);
    insert_joined_metadata(&mut metadata, "system.wifiSsids", &values.wifi_ssids);
    metadata
}

fn parse_debian_interfaces_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    let mut current_interface: Option<String> = None;
    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["auto" | "allow-hotplug", interfaces @ ..] => {
                for interface in interfaces {
                    push_unique_limited(&mut values.interfaces, (*interface).to_string());
                }
            }
            ["iface", interface, family, method, ..] => {
                current_interface = Some((*interface).to_string());
                push_unique_limited(&mut values.interfaces, (*interface).to_string());
                if *family == "inet" || *family == "inet6" {
                    push_unique_limited(
                        &mut values.methods,
                        format!("{interface}:{family}:{method}"),
                    );
                }
            }
            ["address", address, ..] => {
                push_unique_limited(&mut values.addresses, (*address).to_string());
            }
            ["gateway", gateway, ..] => {
                push_unique_limited(&mut values.gateways, (*gateway).to_string());
            }
            ["dns-nameservers", servers @ ..] => {
                for server in servers {
                    push_unique_limited(&mut values.dns_servers, (*server).to_string());
                }
            }
            ["hwaddress", "ether", mac, ..] => {
                if let Some(interface) = &current_interface {
                    push_unique_limited(&mut values.interfaces, format!("{interface} ({mac})"));
                }
            }
            _ => {}
        }
    }
}

fn parse_ifcfg_metadata(source_id: &str, text: &str, values: &mut LinuxNetworkMetadata) {
    let pairs = parse_key_value_lines(text);
    let interface = pairs
        .get("DEVICE")
        .or_else(|| pairs.get("NAME"))
        .cloned()
        .or_else(|| {
            source_id
                .rsplit('/')
                .next()
                .and_then(|name| name.strip_prefix("ifcfg-"))
                .map(ToString::to_string)
        });

    if let Some(interface) = &interface {
        push_unique_limited(&mut values.interfaces, interface.clone());
    }
    if let Some(address) = pairs.get("IPADDR") {
        let address = pairs
            .get("PREFIX")
            .map(|prefix| format!("{address}/{prefix}"))
            .or_else(|| {
                pairs
                    .get("NETMASK")
                    .map(|netmask| format!("{address}/{netmask}"))
            })
            .unwrap_or_else(|| address.clone());
        push_unique_limited(&mut values.addresses, address);
    }
    if let Some(gateway) = pairs.get("GATEWAY") {
        push_unique_limited(&mut values.gateways, gateway.clone());
    }
    for key in ["DNS1", "DNS2", "DNS3"] {
        if let Some(server) = pairs.get(key) {
            push_unique_limited(&mut values.dns_servers, server.clone());
        }
    }
    if let (Some(interface), Some(method)) = (interface.as_deref(), pairs.get("BOOTPROTO")) {
        push_unique_limited(&mut values.methods, format!("{interface}:inet:{method}"));
    }
}

fn parse_resolv_conf_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["nameserver", server, ..] => {
                push_unique_limited(&mut values.dns_servers, (*server).to_string());
            }
            ["domain", domain, ..] => {
                push_unique_limited(&mut values.search_domains, (*domain).to_string());
            }
            ["search", domains @ ..] => {
                for domain in domains {
                    push_unique_limited(&mut values.search_domains, (*domain).to_string());
                }
            }
            _ => {}
        }
    }
}

fn parse_hosts_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some((address, aliases)) = parts.split_first() else {
            continue;
        };
        if aliases.is_empty() {
            continue;
        }
        let alias_list = aliases.join(",");
        push_unique_limited(
            &mut values.host_aliases,
            truncate_metadata_value(
                &format!("{address}={alias_list}"),
                MAX_SYSTEM_MOUNT_DESCRIPTION_CHARS,
            ),
        );
    }
}

fn parse_network_manager_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    let mut section = "";
    let mut connection_type: Option<String> = None;
    let mut interface: Option<String> = None;

    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_start_matches('[').trim_end_matches(']');
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if value.is_empty() {
            continue;
        }

        match (section, key) {
            ("connection", "id") => {
                push_unique_limited(&mut values.connection_ids, value.to_string());
            }
            ("connection", "uuid") => {
                push_unique_limited(&mut values.connection_uuids, value.to_string());
            }
            ("connection", "type") => {
                connection_type = Some(value.to_string());
            }
            ("connection", "interface-name") => {
                interface = Some(value.to_string());
                push_unique_limited(&mut values.interfaces, value.to_string());
            }
            ("wifi", "ssid") => {
                push_unique_limited(&mut values.wifi_ssids, value.to_string());
            }
            ("wifi", "mac-address") | ("ethernet", "mac-address") => {
                push_unique_limited(&mut values.mac_addresses, value.to_string());
            }
            ("ipv4" | "ipv6", "method") => {
                let interface = interface.as_deref().unwrap_or("unknown");
                let family = if section == "ipv6" { "inet6" } else { "inet" };
                push_unique_limited(&mut values.methods, format!("{interface}:{family}:{value}"));
            }
            ("ipv4" | "ipv6", "addresses") | ("ipv4" | "ipv6", "address1") => {
                collect_network_manager_addresses(value, values);
            }
            ("ipv4" | "ipv6", "gateway") => {
                push_unique_limited(&mut values.gateways, value.to_string());
            }
            ("ipv4" | "ipv6", "dns") => {
                for server in split_network_manager_list(value) {
                    push_unique_limited(&mut values.dns_servers, server);
                }
            }
            ("ipv4" | "ipv6", "dns-search") => {
                for domain in split_network_manager_list(value) {
                    push_unique_limited(&mut values.search_domains, domain);
                }
            }
            _ => {}
        }
    }

    if values.interfaces.is_empty() {
        if let Some(connection_type) = connection_type {
            push_unique_limited(&mut values.interfaces, connection_type);
        }
    }
}

fn parse_systemd_network_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    let mut section = "";
    let mut interface: Option<String> = None;
    let mut netdev_name: Option<String> = None;

    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_start_matches('[').trim_end_matches(']');
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if value.is_empty() {
            continue;
        }

        match (section, key) {
            ("Match", "Name") | ("Link", "Name") => {
                interface = Some(value.to_string());
                for name in split_systemd_network_values(value) {
                    push_unique_limited(&mut values.interfaces, name);
                }
            }
            ("NetDev", "Name") => {
                netdev_name = Some(value.to_string());
                push_unique_limited(&mut values.interfaces, value.to_string());
            }
            ("NetDev", "Kind") => {
                if let Some(name) = netdev_name.as_deref().or(interface.as_deref()) {
                    push_unique_limited(&mut values.methods, format!("{name}:netdev:{value}"));
                }
            }
            ("Network", "DHCP") if value.eq_ignore_ascii_case("yes") => {
                let interface = interface
                    .as_deref()
                    .or(netdev_name.as_deref())
                    .unwrap_or("unknown");
                push_unique_limited(&mut values.methods, format!("{interface}:dhcp"));
            }
            ("Network", "DHCP")
                if value.eq_ignore_ascii_case("ipv4") || value.eq_ignore_ascii_case("ipv6") =>
            {
                let interface = interface
                    .as_deref()
                    .or(netdev_name.as_deref())
                    .unwrap_or("unknown");
                push_unique_limited(&mut values.methods, format!("{interface}:dhcp-{value}"));
            }
            ("Network", "Address") | ("Address", "Address") => {
                push_unique_limited(&mut values.addresses, truncate_metadata_value(value, 120));
            }
            ("Network", "Gateway") | ("Route", "Gateway") => {
                push_unique_limited(&mut values.gateways, truncate_metadata_value(value, 120));
            }
            ("Network", "DNS") => {
                for server in split_systemd_network_values(value) {
                    push_unique_limited(&mut values.dns_servers, server);
                }
            }
            ("Network", "Domains") => {
                for domain in split_systemd_network_values(value) {
                    push_unique_limited(&mut values.search_domains, domain);
                }
            }
            ("Link", "MACAddress") => {
                push_unique_limited(
                    &mut values.mac_addresses,
                    truncate_metadata_value(value, 120),
                );
            }
            _ => {}
        }
    }
}

fn split_systemd_network_values(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .filter_map(|part| {
            let part = part.trim().trim_matches('"').trim_matches('\'');
            (!part.is_empty()).then(|| truncate_metadata_value(part, 120))
        })
        .collect()
}

fn collect_network_manager_addresses(value: &str, values: &mut LinuxNetworkMetadata) {
    for address in value.split(';') {
        let address = address.trim();
        if address.is_empty() {
            continue;
        }
        let mut parts = address
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty());
        if let Some(ip) = parts.next() {
            push_unique_limited(&mut values.addresses, ip.to_string());
        }
        if let Some(gateway) = parts.next() {
            push_unique_limited(&mut values.gateways, gateway.to_string());
        }
    }
}

fn split_network_manager_list(value: &str) -> Vec<String> {
    value
        .split([';', ',', ' '])
        .filter_map(|part| {
            let part = part.trim();
            (!part.is_empty()).then(|| truncate_metadata_value(part, 120))
        })
        .collect()
}

fn parse_netplan_metadata(text: &str, values: &mut LinuxNetworkMetadata) {
    let mut current_interface: Option<String> = None;
    let mut in_nameservers = false;
    let mut pending_address_list = false;
    let mut pending_dns_list = false;

    for raw_line in text.lines() {
        let line = trim_network_config_line(raw_line);
        if line.is_empty() {
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.ends_with(':') {
            let key = trimmed.trim_end_matches(':').trim().trim_matches('"');
            if key == "nameservers" {
                in_nameservers = true;
            } else {
                in_nameservers = false;
                pending_dns_list = false;
            }
            if is_netplan_interface_key(key) {
                current_interface = Some(key.to_string());
                push_unique_limited(&mut values.interfaces, key.to_string());
            }
            continue;
        }

        if let Some(value) = trimmed.strip_prefix("- ") {
            if pending_dns_list || in_nameservers {
                for server in split_config_values(value) {
                    push_unique_limited(&mut values.dns_servers, server);
                }
            } else if pending_address_list {
                for address in split_config_values(value) {
                    push_unique_limited(&mut values.addresses, address);
                }
            }
            continue;
        }

        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        pending_address_list = false;
        pending_dns_list = false;

        match key {
            "addresses" if in_nameservers => {
                if value.is_empty() {
                    pending_dns_list = true;
                } else {
                    for server in split_config_values(value) {
                        push_unique_limited(&mut values.dns_servers, server);
                    }
                }
            }
            "addresses" => {
                if value.is_empty() {
                    pending_address_list = true;
                } else {
                    for address in split_config_values(value) {
                        push_unique_limited(&mut values.addresses, address);
                    }
                }
            }
            "gateway4" | "gateway6" => {
                for gateway in split_config_values(value) {
                    push_unique_limited(&mut values.gateways, gateway);
                }
            }
            "dhcp4" | "dhcp6" if value.eq_ignore_ascii_case("true") => {
                let interface = current_interface.as_deref().unwrap_or("unknown");
                let family = if key == "dhcp6" { "inet6" } else { "inet" };
                push_unique_limited(&mut values.methods, format!("{interface}:{family}:dhcp"));
            }
            _ => {}
        }
    }
}

fn trim_network_config_line(line: &str) -> &str {
    line.split_once('#')
        .map_or(line, |(before, _)| before)
        .trim()
}

fn is_netplan_interface_key(key: &str) -> bool {
    !matches!(
        key,
        "network"
            | "version"
            | "renderer"
            | "ethernets"
            | "wifis"
            | "bridges"
            | "bonds"
            | "vlans"
            | "addresses"
            | "nameservers"
            | "routes"
            | "gateway4"
            | "gateway6"
            | "dhcp4"
            | "dhcp6"
            | "optional"
            | "match"
            | "set-name"
    )
}

fn split_config_values(value: &str) -> Vec<String> {
    value
        .trim()
        .trim_matches('[')
        .trim_matches(']')
        .split([',', ' '])
        .filter_map(|part| {
            let part = part.trim().trim_matches('"').trim_matches('\'');
            (!part.is_empty()).then(|| truncate_metadata_value(part, 120))
        })
        .collect()
}

pub(super) fn parse_iptables_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let mut tables = Vec::new();
    let mut chains = Vec::new();
    let mut policies = Vec::new();
    let mut rule_count = 0usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(table) = line.strip_prefix('*') {
            push_unique_limited(&mut tables, table.to_string());
            continue;
        }
        if let Some(chain) = line.strip_prefix(':') {
            let mut parts = chain.split_whitespace();
            let Some(name) = parts.next() else {
                continue;
            };
            push_unique_limited(&mut chains, name.to_string());
            if let Some(policy) = parts.next().filter(|policy| *policy != "-") {
                push_unique_limited(&mut policies, format!("{name}:{policy}"));
            }
            continue;
        }
        if line.starts_with("-A ") || line.starts_with("-I ") {
            rule_count = rule_count.saturating_add(1);
        }
    }

    metadata.insert(
        "system.firewallConfigType".to_string(),
        "iptables".to_string(),
    );
    if rule_count > 0 {
        metadata.insert(
            "system.firewallRuleCount".to_string(),
            rule_count.to_string(),
        );
    }
    insert_joined_metadata(&mut metadata, "system.firewallTables", &tables);
    insert_joined_metadata(&mut metadata, "system.firewallChains", &chains);
    insert_joined_metadata(&mut metadata, "system.firewallPolicies", &policies);
    metadata
}
