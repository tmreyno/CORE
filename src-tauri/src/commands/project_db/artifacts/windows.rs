// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::{insert_joined_metadata, push_unique_limited, truncate_metadata_value};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::BTreeMap;

pub(super) fn parse_windows_wifi_profile_metadata(text: &str) -> BTreeMap<String, String> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);

    let mut metadata = BTreeMap::new();
    let mut element_stack: Vec<String> = Vec::new();
    let mut profile_names = Vec::new();
    let mut ssids = Vec::new();
    let mut auth_types = Vec::new();
    let mut encryption_types = Vec::new();
    let mut connection_modes = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                element_stack
                    .push(String::from_utf8_lossy(element.local_name().as_ref()).to_string());
            }
            Ok(Event::End(_)) => {
                element_stack.pop();
            }
            Ok(Event::Text(text_event)) => {
                let Ok(text) = text_event.unescape() else {
                    continue;
                };
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                let current = element_stack.last().map(String::as_str).unwrap_or("");
                match current {
                    "name" if element_stack.iter().any(|element| element == "SSID") => {
                        push_unique_limited(&mut ssids, truncate_metadata_value(text, 120));
                    }
                    "name" if element_stack.iter().any(|element| element == "WLANProfile") => {
                        push_unique_limited(&mut profile_names, truncate_metadata_value(text, 120));
                    }
                    "authentication" => {
                        push_unique_limited(&mut auth_types, truncate_metadata_value(text, 120));
                    }
                    "encryption" => {
                        push_unique_limited(
                            &mut encryption_types,
                            truncate_metadata_value(text, 120),
                        );
                    }
                    "connectionMode" => {
                        push_unique_limited(
                            &mut connection_modes,
                            truncate_metadata_value(text, 120),
                        );
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    if profile_names.is_empty()
        && ssids.is_empty()
        && auth_types.is_empty()
        && encryption_types.is_empty()
        && connection_modes.is_empty()
    {
        return metadata;
    }

    metadata.insert(
        "system.networkConfigType".to_string(),
        "windows-wlan-profile".to_string(),
    );
    insert_joined_metadata(&mut metadata, "system.connectionIds", &profile_names);
    insert_joined_metadata(&mut metadata, "system.wifiSsids", &ssids);
    insert_joined_metadata(&mut metadata, "system.wifiAuthTypes", &auth_types);
    insert_joined_metadata(
        &mut metadata,
        "system.wifiEncryptionTypes",
        &encryption_types,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.networkConnectionModes",
        &connection_modes,
    );
    metadata
}

pub(super) fn parse_windows_firewall_log_metadata(text: &str) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    let mut entries = 0usize;
    let mut allowed = 0usize;
    let mut dropped = 0usize;
    let mut protocols = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 {
            continue;
        }
        entries = entries.saturating_add(1);
        match fields.get(2).copied().unwrap_or_default() {
            "ALLOW" => allowed = allowed.saturating_add(1),
            "DROP" => dropped = dropped.saturating_add(1),
            _ => {}
        }
        if let Some(protocol) = fields.get(3) {
            push_unique_limited(&mut protocols, (*protocol).to_string());
        }
    }

    metadata.insert(
        "system.firewallConfigType".to_string(),
        "windows-firewall-log".to_string(),
    );
    if entries > 0 {
        metadata.insert(
            "system.firewallLogEntryCount".to_string(),
            entries.to_string(),
        );
    }
    if allowed > 0 {
        metadata.insert(
            "system.firewallAllowedCount".to_string(),
            allowed.to_string(),
        );
    }
    if dropped > 0 {
        metadata.insert(
            "system.firewallDroppedCount".to_string(),
            dropped.to_string(),
        );
    }
    insert_joined_metadata(&mut metadata, "system.firewallProtocols", &protocols);
    metadata
}

#[derive(Default)]
struct WindowsSetupLogMetadata {
    line_count: usize,
    device_install_count: usize,
    computer_names: Vec<String>,
    host_os_versions: Vec<String>,
    setup_build_versions: Vec<String>,
    manufacturers: Vec<String>,
    models: Vec<String>,
    bios_versions: Vec<String>,
    architectures: Vec<String>,
    device_hardware_ids: Vec<String>,
    device_descriptions: Vec<String>,
    driver_providers: Vec<String>,
    driver_versions: Vec<String>,
    inf_names: Vec<String>,
}

pub(super) fn parse_windows_setup_log_metadata(
    source_id: &str,
    text: &str,
) -> BTreeMap<String, String> {
    let mut values = WindowsSetupLogMetadata::default();
    let setup_type = if source_id.ends_with("/setupapi.dev.log") {
        "setupapi-dev"
    } else if source_id.ends_with("/setupapi.app.log") {
        "setupapi-app"
    } else if source_id.ends_with("/setuperr.log") {
        "setup-error"
    } else {
        "setup-action"
    };

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        values.line_count = values.line_count.saturating_add(1);
        collect_windows_setup_log_line(line, &mut values);
    }

    windows_setup_log_metadata_to_map(values, setup_type)
}

fn collect_windows_setup_log_line(line: &str, values: &mut WindowsSetupLogMetadata) {
    collect_marker_value(
        line,
        &[
            "computername",
            "computer name",
            "machine name",
            "target computer name",
        ],
        &mut values.computer_names,
        120,
    );
    collect_marker_value(
        line,
        &[
            "host os version",
            "source os version",
            "detected os version",
        ],
        &mut values.host_os_versions,
        120,
    );
    collect_marker_value(
        line,
        &["setup build version", "setup version", "build version"],
        &mut values.setup_build_versions,
        120,
    );
    collect_marker_value(
        line,
        &["system manufacturer", "manufacturer"],
        &mut values.manufacturers,
        120,
    );
    collect_marker_value(
        line,
        &[
            "system product name",
            "product name",
            "system model",
            "model",
        ],
        &mut values.models,
        120,
    );
    collect_marker_value(
        line,
        &["bios version", "firmware version"],
        &mut values.bios_versions,
        120,
    );
    collect_marker_value(
        line,
        &["architecture", "processor architecture"],
        &mut values.architectures,
        80,
    );

    if let Some(hardware_id) = extract_setupapi_device_hardware_id(line) {
        values.device_install_count = values.device_install_count.saturating_add(1);
        push_unique_limited(&mut values.device_hardware_ids, hardware_id);
    }
    collect_setupapi_value(
        line,
        "device description",
        &mut values.device_descriptions,
        160,
    );
    collect_setupapi_value(line, "provider", &mut values.driver_providers, 120);
    collect_setupapi_value(line, "driver version", &mut values.driver_versions, 120);
    collect_setupapi_value(line, "original inf name", &mut values.inf_names, 120);
    collect_setupapi_value(line, "inf name", &mut values.inf_names, 120);
}

fn windows_setup_log_metadata_to_map(
    values: WindowsSetupLogMetadata,
    setup_type: &str,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert("system.setupLogType".to_string(), setup_type.to_string());
    if values.line_count > 0 {
        metadata.insert(
            "system.setupLogLineCount".to_string(),
            values.line_count.to_string(),
        );
    }
    if values.device_install_count > 0 {
        metadata.insert(
            "system.setupDeviceInstallCount".to_string(),
            values.device_install_count.to_string(),
        );
    }
    insert_joined_metadata(
        &mut metadata,
        "system.setupComputerNames",
        &values.computer_names,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupHostOsVersions",
        &values.host_os_versions,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupBuildVersions",
        &values.setup_build_versions,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupManufacturers",
        &values.manufacturers,
    );
    insert_joined_metadata(&mut metadata, "system.setupModels", &values.models);
    insert_joined_metadata(
        &mut metadata,
        "system.setupBiosVersions",
        &values.bios_versions,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupArchitectures",
        &values.architectures,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupDeviceHardwareIds",
        &values.device_hardware_ids,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupDeviceDescriptions",
        &values.device_descriptions,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupDriverProviders",
        &values.driver_providers,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.setupDriverVersions",
        &values.driver_versions,
    );
    insert_joined_metadata(&mut metadata, "system.setupInfNames", &values.inf_names);
    metadata
}

fn collect_marker_value(line: &str, markers: &[&str], values: &mut Vec<String>, max_chars: usize) {
    for marker in markers {
        if let Some(value) = setup_log_value_after_marker(line, marker) {
            push_unique_limited(values, truncate_metadata_value(&value, max_chars));
            return;
        }
    }
}

fn collect_setupapi_value(line: &str, marker: &str, values: &mut Vec<String>, max_chars: usize) {
    if let Some(value) = setup_log_value_after_marker(line, marker) {
        push_unique_limited(values, truncate_metadata_value(&value, max_chars));
    }
}

fn setup_log_value_after_marker(line: &str, marker: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let marker_start = lower.find(marker)?;
    let after_marker = line.get(marker_start + marker.len()..)?;
    let separator_index = after_marker.find([':', '=', '-'])?;
    let value = after_marker
        .get(separator_index + 1..)?
        .trim()
        .trim_matches(['"', '\'', '[', ']']);
    if setup_log_value_is_useful(value) {
        Some(value.to_string())
    } else {
        None
    }
}

fn setup_log_value_is_useful(value: &str) -> bool {
    !value.is_empty()
        && value.chars().any(|ch| ch.is_ascii_alphanumeric())
        && !matches!(
            value.to_ascii_lowercase().as_str(),
            "none" | "unknown" | "n/a"
        )
}

fn extract_setupapi_device_hardware_id(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    if !lower.contains("device install") {
        return None;
    }
    let (_, raw) = line.split_once(" - ")?;
    let candidate = raw.trim().trim_end_matches(']').trim();
    if candidate.contains('\\') || candidate.contains("VEN_") || candidate.contains("VID_") {
        Some(truncate_metadata_value(candidate, 180))
    } else {
        None
    }
}
