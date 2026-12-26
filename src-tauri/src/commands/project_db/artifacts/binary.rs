// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::{
    artifact_extension_matches, insert_joined_metadata, push_unique_limited,
    truncate_metadata_value, MAX_SYSTEM_IDENTITY_LIST_ITEMS,
};
use crate::artifact_readers::binary::{analyze_binary_bytes, BinaryFormat, BinaryInfo};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{read_range_fully, NormalizedArtifact};
use std::collections::BTreeMap;

const BINARY_ARTIFACT_SOURCE_MAX_BYTES: u64 = 512 * 1024 * 1024;

pub(super) async fn enrich_binary_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    if !is_binary_artifact(artifact) {
        return Ok(());
    }

    let source = source.clone();
    let metadata_result =
        tauri::async_runtime::spawn_blocking(move || binary_artifact_metadata_from_source(&source))
            .await
            .map_err(|e| format!("Binary artifact metadata task failed: {e}"))?;

    match metadata_result {
        Ok(metadata) => {
            let is_driver = metadata
                .get("pe.isDriver")
                .is_some_and(|value| value == "true");
            if is_driver {
                artifact.category = "system".to_string();
                artifact.type_description = metadata
                    .get("pe.driverType")
                    .map(|driver_type| format!("Windows {driver_type}"))
                    .unwrap_or_else(|| "Windows Driver Artifact".to_string());
            }
            artifact.metadata.extend(metadata);
        }
        Err(error) => {
            artifact.metadata.insert(
                "binary.analysisStatus".to_string(),
                "unavailable".to_string(),
            );
            artifact.metadata.insert(
                "binary.analysisError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    Ok(())
}

pub(super) fn is_binary_artifact(artifact: &NormalizedArtifact) -> bool {
    artifact.category == "executable"
        || artifact
            .mime_type
            .as_deref()
            .is_some_and(|mime| mime.contains("executable") || mime.contains("mach-binary"))
        || artifact_extension_matches(
            artifact,
            &[
                "sys", "drv", "ko", "exe", "dll", "ocx", "efi", "elf", "so", "dylib", "kext",
            ],
        )
}

pub(super) fn is_binary_driver_artifact_source(source_id: &str) -> bool {
    let source_id = source_id.replace('\\', "/").to_ascii_lowercase();
    let file_name = source_id.rsplit('/').next().unwrap_or("");
    if file_name.ends_with(".sys") || file_name.ends_with(".drv") {
        return source_id.contains("/windows/system32/drivers/")
            || source_id.contains("/winnt/system32/drivers/")
            || source_id.contains("/system32/drivers/")
            || source_id.contains("/drivers/");
    }

    file_name.ends_with(".ko")
        && (source_id.contains("/lib/modules/")
            || source_id.contains("/usr/lib/modules/")
            || source_id.contains("/kernel/drivers/"))
}

fn binary_artifact_metadata_from_source(
    source: &HashSourceInput,
) -> Result<BTreeMap<String, String>, String> {
    let byte_source = open_hash_source(source)?;
    let source_id = byte_source.source_ref().display_id();
    let size = byte_source.len().map_err(|e| e.to_string())?;
    if size > BINARY_ARTIFACT_SOURCE_MAX_BYTES {
        return Err(format!(
            "Binary artifact source is too large for analysis: {size} bytes > {BINARY_ARTIFACT_SOURCE_MAX_BYTES} bytes"
        ));
    }

    let read_len = usize::try_from(size)
        .map_err(|_| format!("Binary artifact source size does not fit this platform: {size}"))?;
    let data = if read_len > 0 {
        read_range_fully(byte_source.as_ref(), 0, read_len).map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };
    let info = analyze_binary_bytes(source_id, &data).map_err(|e| e.to_string())?;
    Ok(binary_artifact_metadata_from_info(&info))
}

pub(super) fn binary_artifact_metadata_from_info(info: &BinaryInfo) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert("binary.analysisStatus".to_string(), "parsed".to_string());
    metadata.insert(
        "binary.format".to_string(),
        binary_format_name(&info.format).to_string(),
    );
    metadata.insert("binary.architecture".to_string(), info.architecture.clone());
    metadata.insert("binary.is64Bit".to_string(), info.is_64bit.to_string());
    metadata.insert("binary.fileSize".to_string(), info.file_size.to_string());
    metadata.insert(
        "binary.importLibraryCount".to_string(),
        info.imports.len().to_string(),
    );
    metadata.insert(
        "binary.exportCount".to_string(),
        info.exports.len().to_string(),
    );
    metadata.insert(
        "binary.sectionCount".to_string(),
        info.sections.len().to_string(),
    );
    metadata.insert(
        "binary.stringCount".to_string(),
        info.strings.len().to_string(),
    );
    if let Some(entry_point) = info.entry_point {
        metadata.insert(
            "binary.entryPoint".to_string(),
            format!("0x{entry_point:x}"),
        );
    }
    if !info.imports.is_empty() {
        let libraries: Vec<String> = info
            .imports
            .iter()
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|import| import.library.clone())
            .collect();
        insert_joined_metadata(&mut metadata, "binary.importLibraries", &libraries);
    }
    if !info.exports.is_empty() {
        let exports: Vec<String> = info
            .exports
            .iter()
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|export| export.name.clone())
            .collect();
        insert_joined_metadata(&mut metadata, "binary.exports", &exports);
    }
    if !info.sections.is_empty() {
        let sections: Vec<String> = info
            .sections
            .iter()
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|section| section.name.clone())
            .collect();
        insert_joined_metadata(&mut metadata, "binary.sections", &sections);

        let section_characteristics: Vec<String> = info
            .sections
            .iter()
            .filter(|section| !section.characteristics_detail.is_empty())
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|section| {
                format!(
                    "{}={}",
                    section.name,
                    section.characteristics_detail.join(",")
                )
            })
            .collect();
        insert_joined_metadata(
            &mut metadata,
            "binary.sectionCharacteristics",
            &section_characteristics,
        );

        let executable_sections: Vec<String> = info
            .sections
            .iter()
            .filter(|section| {
                section
                    .characteristics_detail
                    .iter()
                    .any(|value| value == "executable" || value == "contains-code")
            })
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|section| section.name.clone())
            .collect();
        insert_joined_metadata(
            &mut metadata,
            "binary.executableSections",
            &executable_sections,
        );

        let writable_sections: Vec<String> = info
            .sections
            .iter()
            .filter(|section| {
                section
                    .characteristics_detail
                    .iter()
                    .any(|value| value == "writable")
            })
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|section| section.name.clone())
            .collect();
        insert_joined_metadata(&mut metadata, "binary.writableSections", &writable_sections);

        if let Some(max_entropy) = info
            .sections
            .iter()
            .filter_map(|section| section.entropy)
            .max_by(f64::total_cmp)
        {
            metadata.insert(
                "binary.maxSectionEntropy".to_string(),
                format!("{max_entropy:.3}"),
            );
        }

        let high_entropy_sections: Vec<String> = info
            .sections
            .iter()
            .filter_map(|section| {
                let entropy = section.entropy?;
                (entropy >= 7.0).then(|| format!("{}={entropy:.3}", section.name))
            })
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .collect();
        insert_joined_metadata(
            &mut metadata,
            "binary.highEntropySections",
            &high_entropy_sections,
        );
    }
    if !info.strings.is_empty() {
        let strings: Vec<String> = info
            .strings
            .iter()
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .cloned()
            .collect();
        insert_joined_metadata(&mut metadata, "binary.strings", &strings);
    }

    metadata.insert(
        "binary.hasDebugInfo".to_string(),
        info.has_debug_info.to_string(),
    );
    metadata.insert(
        "binary.isStripped".to_string(),
        info.is_stripped.to_string(),
    );
    metadata.insert(
        "binary.hasCodeSigning".to_string(),
        info.has_code_signing.to_string(),
    );

    if let Some(timestamp) = info.pe_timestamp {
        metadata.insert("pe.timestamp".to_string(), timestamp.to_string());
    }
    if let Some(checksum) = info.pe_checksum {
        metadata.insert("pe.checksum".to_string(), format!("0x{checksum:08x}"));
    }
    if let Some(subsystem) = &info.pe_subsystem {
        metadata.insert("pe.subsystem".to_string(), subsystem.clone());
    }
    if let Some(version) = &info.pe_linker_version {
        metadata.insert("pe.linkerVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_os_version {
        metadata.insert("pe.osVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_image_version {
        metadata.insert("pe.imageVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_subsystem_version {
        metadata.insert("pe.subsystemVersion".to_string(), version.clone());
    }
    if let Some(image_base) = info.pe_image_base {
        metadata.insert("pe.imageBase".to_string(), format!("0x{image_base:x}"));
    }
    if let Some(section_alignment) = info.pe_section_alignment {
        metadata.insert(
            "pe.sectionAlignment".to_string(),
            section_alignment.to_string(),
        );
    }
    if let Some(file_alignment) = info.pe_file_alignment {
        metadata.insert("pe.fileAlignment".to_string(), file_alignment.to_string());
    }
    if let Some(size_of_image) = info.pe_size_of_image {
        metadata.insert("pe.sizeOfImage".to_string(), size_of_image.to_string());
    }
    if let Some(size_of_headers) = info.pe_size_of_headers {
        metadata.insert("pe.sizeOfHeaders".to_string(), size_of_headers.to_string());
    }
    if let Some(characteristics) = &info.pe_dll_characteristics {
        metadata.insert("pe.dllCharacteristics".to_string(), characteristics.clone());
    }
    insert_joined_metadata(
        &mut metadata,
        "pe.dllCharacteristicsDetail",
        &info.pe_dll_characteristics_detail,
    );
    if let Some(size) = info.pe_certificate_table_size {
        metadata.insert("pe.certificateTableSize".to_string(), size.to_string());
    }
    metadata.insert("pe.isDriver".to_string(), info.pe_is_driver.to_string());
    if let Some(driver_type) = &info.pe_driver_type {
        metadata.insert("pe.driverType".to_string(), driver_type.clone());
    }
    insert_joined_metadata(
        &mut metadata,
        "pe.driverIndicators",
        &info.pe_driver_indicators,
    );
    for (key, value) in &info.pe_version_info {
        metadata.insert(format!("pe.version.{key}"), value.clone());
    }
    if info.pe_is_driver {
        insert_pe_driver_string_metadata(&mut metadata, &info.strings);
    }
    if is_linux_kernel_module_path(&info.path) {
        insert_linux_kernel_module_string_metadata(&mut metadata, &info.strings);
    }

    if let Some(cpu_type) = &info.macho_cpu_type {
        metadata.insert("macho.cpuType".to_string(), cpu_type.clone());
    }
    if let Some(filetype) = &info.macho_filetype {
        metadata.insert("macho.fileType".to_string(), filetype.clone());
    }

    metadata
}

#[derive(Default)]
pub(super) struct LinuxKernelModuleMetadata {
    pub(super) names: Vec<String>,
    pub(super) versions: Vec<String>,
    pub(super) vermagic: Vec<String>,
    pub(super) licenses: Vec<String>,
    pub(super) authors: Vec<String>,
    pub(super) descriptions: Vec<String>,
    pub(super) aliases: Vec<String>,
    pub(super) dependencies: Vec<String>,
    pub(super) firmware: Vec<String>,
    pub(super) signers: Vec<String>,
    pub(super) signatures: Vec<String>,
}

pub(super) fn is_linux_kernel_module_path(path: &str) -> bool {
    path.replace('\\', "/")
        .to_ascii_lowercase()
        .ends_with(".ko")
}

fn insert_linux_kernel_module_string_metadata(
    metadata: &mut BTreeMap<String, String>,
    strings: &[String],
) {
    let values = linux_kernel_module_metadata_from_strings(strings);
    if !values.has_values() {
        return;
    }

    metadata.insert("linux.moduleDetected".to_string(), "true".to_string());
    insert_joined_metadata(metadata, "linux.moduleNames", &values.names);
    insert_joined_metadata(metadata, "linux.moduleVersions", &values.versions);
    insert_joined_metadata(metadata, "linux.moduleVermagic", &values.vermagic);
    insert_joined_metadata(metadata, "linux.moduleLicenses", &values.licenses);
    insert_joined_metadata(metadata, "linux.moduleAuthors", &values.authors);
    insert_joined_metadata(metadata, "linux.moduleDescriptions", &values.descriptions);
    insert_joined_metadata(metadata, "linux.moduleAliases", &values.aliases);
    insert_joined_metadata(metadata, "linux.moduleDependencies", &values.dependencies);
    insert_joined_metadata(metadata, "linux.moduleFirmware", &values.firmware);
    insert_joined_metadata(metadata, "linux.moduleSigners", &values.signers);
    insert_joined_metadata(metadata, "linux.moduleSignatures", &values.signatures);
}

pub(super) fn linux_kernel_module_metadata_from_strings(
    strings: &[String],
) -> LinuxKernelModuleMetadata {
    let mut values = LinuxKernelModuleMetadata::default();
    for value in strings {
        let Some((key, value)) = split_linux_module_info(value) else {
            continue;
        };
        match key {
            "name" => push_unique_limited(&mut values.names, value),
            "version" => push_unique_limited(&mut values.versions, value),
            "vermagic" => push_unique_limited(&mut values.vermagic, value),
            "license" => push_unique_limited(&mut values.licenses, value),
            "author" => push_unique_limited(&mut values.authors, value),
            "description" => push_unique_limited(&mut values.descriptions, value),
            "alias" => push_unique_limited(&mut values.aliases, value),
            "depends" => {
                for dependency in value.split(',') {
                    let dependency = dependency.trim();
                    if !dependency.is_empty() {
                        push_unique_limited(
                            &mut values.dependencies,
                            truncate_metadata_value(dependency, 120),
                        );
                    }
                }
            }
            "firmware" => push_unique_limited(&mut values.firmware, value),
            "signer" => push_unique_limited(&mut values.signers, value),
            "sig_key" | "sig_hashalgo" => push_unique_limited(
                &mut values.signatures,
                truncate_metadata_value(&format!("{key}={value}"), 180),
            ),
            _ => {}
        }
    }
    values
}

impl LinuxKernelModuleMetadata {
    pub(super) fn has_values(&self) -> bool {
        !self.names.is_empty()
            || !self.versions.is_empty()
            || !self.vermagic.is_empty()
            || !self.licenses.is_empty()
            || !self.authors.is_empty()
            || !self.descriptions.is_empty()
            || !self.aliases.is_empty()
            || !self.dependencies.is_empty()
            || !self.firmware.is_empty()
            || !self.signers.is_empty()
            || !self.signatures.is_empty()
    }
}

fn split_linux_module_info(value: &str) -> Option<(&str, String)> {
    let (key, value) = value.split_once('=')?;
    let key = key.trim();
    if !linux_module_info_key_is_supported(key) {
        return None;
    }
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    Some((key, truncate_metadata_value(value, 180)))
}

fn linux_module_info_key_is_supported(key: &str) -> bool {
    matches!(
        key,
        "name"
            | "version"
            | "vermagic"
            | "license"
            | "author"
            | "description"
            | "alias"
            | "depends"
            | "firmware"
            | "signer"
            | "sig_key"
            | "sig_hashalgo"
    )
}

fn insert_pe_driver_string_metadata(metadata: &mut BTreeMap<String, String>, strings: &[String]) {
    let mut service_names = Vec::new();
    let mut device_names = Vec::new();
    let mut dos_device_names = Vec::new();
    let mut registry_paths = Vec::new();
    let mut pdb_paths = Vec::new();
    let mut urls = Vec::new();
    let mut guids = Vec::new();

    for value in strings {
        if let Some(service_name) = extract_windows_driver_service_name(value) {
            push_unique_limited(&mut service_names, service_name);
        }
        if let Some(device_name) = extract_windows_object_name(value, "\\device\\") {
            push_unique_limited(&mut device_names, device_name);
        }
        if let Some(dos_device_name) = extract_windows_object_name(value, "\\dosdevices\\") {
            push_unique_limited(&mut dos_device_names, dos_device_name);
        }
        if let Some(registry_path) = extract_windows_driver_registry_path(value) {
            push_unique_limited(&mut registry_paths, registry_path);
        }
        if let Some(pdb_path) = extract_windows_driver_pdb_path(value) {
            push_unique_limited(&mut pdb_paths, pdb_path);
        }
        if let Some(url) = extract_embedded_url(value) {
            push_unique_limited(&mut urls, url);
        }
        if let Some(guid) = extract_braced_guid(value) {
            push_unique_limited(&mut guids, guid);
        }
    }

    insert_joined_metadata(metadata, "pe.driverServiceNames", &service_names);
    insert_joined_metadata(metadata, "pe.driverDeviceNames", &device_names);
    insert_joined_metadata(metadata, "pe.driverDosDeviceNames", &dos_device_names);
    insert_joined_metadata(metadata, "pe.driverRegistryPaths", &registry_paths);
    insert_joined_metadata(metadata, "pe.driverPdbPaths", &pdb_paths);
    insert_joined_metadata(metadata, "pe.driverUrls", &urls);
    insert_joined_metadata(metadata, "pe.driverGuids", &guids);
}

fn extract_windows_driver_service_name(value: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    for marker in [
        "\\currentcontrolset\\services\\",
        "\\controlset001\\services\\",
        "\\controlset002\\services\\",
        "\\controlset003\\services\\",
    ] {
        if let Some(name) = extract_after_marker(&normalized, marker) {
            return Some(name);
        }
    }
    None
}

fn extract_windows_object_name(value: &str, marker: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    extract_after_marker(&normalized, marker)
}

fn extract_windows_driver_registry_path(value: &str) -> Option<String> {
    extract_segment_starting_with(value, "\\registry\\machine\\")
        .or_else(|| extract_segment_starting_with(value, "system\\currentcontrolset\\services\\"))
        .or_else(|| extract_segment_starting_with(value, "system\\controlset001\\services\\"))
        .map(|value| value.replace('/', "\\"))
}

fn extract_windows_driver_pdb_path(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let end = lower.find(".pdb")?.checked_add(4)?;
    let prefix = value.get(..end)?;
    let start = prefix
        .rfind(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\''))
        .map(|index| index + 1)
        .unwrap_or(0);
    let candidate = prefix.get(start..)?.trim_matches(['\0', '"', '\'']);
    if candidate.len() < 5 || !(candidate.contains('\\') || candidate.contains('/')) {
        return None;
    }
    Some(truncate_metadata_value(candidate, 180))
}

fn extract_embedded_url(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let start = lower.find("https://").or_else(|| lower.find("http://"))?;
    let raw = value.get(start..)?;
    let end = raw
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']'))
        .unwrap_or(raw.len());
    let candidate = raw.get(..end)?.trim_end_matches(['.', ',', ';']);
    Some(truncate_metadata_value(candidate, 180)).filter(|value| value.contains("://"))
}

fn extract_braced_guid(value: &str) -> Option<String> {
    let start = value.find('{')?;
    let end = value.get(start..)?.find('}')?.checked_add(start + 1)?;
    let candidate = value.get(start..end)?;
    if is_braced_guid(candidate) {
        Some(candidate.to_ascii_uppercase())
    } else {
        None
    }
}

fn is_braced_guid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 38 || bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate().skip(1).take(36) {
        match index {
            9 | 14 | 19 | 24 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

fn extract_segment_starting_with(value: &str, marker: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    let lower = normalized.to_ascii_lowercase();
    let start = lower.find(marker)?;
    let raw = normalized.get(start..)?;
    let end = raw
        .find(|ch: char| ch == ';' || ch == '"' || ch == '\'' || ch.is_whitespace())
        .unwrap_or(raw.len());
    let candidate = raw.get(..end)?.trim_matches([':', '.', '\\']);
    if candidate.is_empty() {
        return None;
    }
    Some(truncate_metadata_value(candidate, 180))
}

fn extract_after_marker(value: &str, marker: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let start = lower.find(marker)?.checked_add(marker.len())?;
    let raw = value.get(start..)?;
    let end = raw
        .find(|ch: char| {
            ch == '\\' || ch == '/' || ch == ';' || ch == '"' || ch == '\'' || ch.is_whitespace()
        })
        .unwrap_or(raw.len());
    let candidate = raw.get(..end)?.trim_matches([':', '.']);
    if candidate.is_empty()
        || !candidate.chars().any(|ch| ch.is_ascii_alphanumeric())
        || !candidate
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
    {
        return None;
    }
    Some(truncate_metadata_value(candidate, 120))
}

fn binary_format_name(format: &BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::PE32 => "PE32",
        BinaryFormat::PE64 => "PE64",
        BinaryFormat::ELF32 => "ELF32",
        BinaryFormat::ELF64 => "ELF64",
        BinaryFormat::MachO32 => "MachO32",
        BinaryFormat::MachO64 => "MachO64",
        BinaryFormat::MachOFat => "MachOFat",
        BinaryFormat::Unknown => "Unknown",
    }
}
