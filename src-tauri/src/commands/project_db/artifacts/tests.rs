// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::binary::{
    binary_artifact_metadata_from_info, is_binary_artifact, is_binary_driver_artifact_source,
    is_linux_kernel_module_path, linux_kernel_module_metadata_from_strings,
};
use super::identity::{
    is_system_identity_source, source_input_identity_path, system_identity_metadata_from_bytes,
};
use super::images::{image_artifact_metadata_from_exif, is_image_artifact};
use super::normalization::{
    bounded_artifact_json_text, bounded_artifact_record_for_response, normalized_to_db_artifact,
    ARTIFACT_TRUNCATED_SUFFIX, DEFAULT_ARTIFACT_EXTRACTOR, MAX_ARTIFACT_EXTRACTOR_CHARS,
    MAX_ARTIFACT_FIELD_CHARS, MAX_ARTIFACT_JSON_CHARS, MAX_ARTIFACT_JSON_ITEMS,
    MAX_ARTIFACT_METADATA_ENTRIES, MAX_ARTIFACT_PREVIEW_CHARS,
};
use super::registry::{
    collect_windows_driver_service_metadata, collect_windows_mounted_device_name,
    collect_windows_network_list_metadata, collect_windows_profile_list_metadata,
    extract_windows_volume_guid_name, is_useful_windows_network_value, is_windows_drive_letter,
    is_windows_driver_image_path, is_windows_registry_identity_source,
    registry_sam_account_metadata_from_names, registry_security_metadata_from_names,
    registry_value_text, registry_value_texts, split_windows_registry_network_list,
    stage_registry_identity_source, windows_driver_service_metadata_to_map,
    windows_driver_service_type_name, windows_mounted_devices_metadata_to_map,
    windows_network_category_name, windows_network_list_metadata_to_map,
    windows_profile_list_metadata_to_map, windows_profile_name_from_path,
    windows_service_start_name, windows_tcpip_interface_metadata_to_map,
    WindowsDriverServiceMetadata, WindowsMountedDevicesMetadata, WindowsNetworkListMetadata,
    WindowsProfileListMetadata, WindowsTcpipInterfaceMetadata,
    WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES,
    WINDOWS_SOFTWARE_OEM_INFORMATION_REGISTRY_VALUES, WINDOWS_SYSTEM_INFORMATION_REGISTRY_VALUES,
};
use super::source_cache::checked_sqlite_copy_offset_add;
use super::sqlite::{is_sqlite_artifact, sqlite_artifact_metadata_from_source, sqlite_total_rows};
use super::{
    extract_project_db_artifact_record, persistence, push_unique_limited,
    MAX_ARTIFACT_METADATA_VALUE_CHARS,
};
use crate::commands::hash::HashSourceInput;
use crate::common::{EvidenceByteSource, NormalizedArtifact};
use crate::project_db::DbNormalizedArtifact;
use crate::viewer::document::binary::{BinaryFormat, BinaryInfo};
use crate::viewer::document::exif::ExifMetadata;
use notatin::cell_value::CellValue;
use std::collections::BTreeMap;
use std::fs;

use crate::common::{EvidenceSourceError, EvidenceSourceRef, EvidenceSourceResult};
use rusqlite::Connection;

struct TestByteSource {
    source_ref: EvidenceSourceRef,
    declared_len: u64,
    data: Vec<u8>,
    max_chunk: usize,
}

impl TestByteSource {
    fn new(declared_len: u64, data: &[u8], max_chunk: usize) -> Self {
        Self {
            source_ref: EvidenceSourceRef::LocalFile {
                path: "test-source.sqlite".to_string(),
            },
            declared_len,
            data: data.to_vec(),
            max_chunk,
        }
    }

    fn with_source_ref(
        source_ref: EvidenceSourceRef,
        declared_len: u64,
        data: &[u8],
        max_chunk: usize,
    ) -> Self {
        Self {
            source_ref,
            declared_len,
            data: data.to_vec(),
            max_chunk,
        }
    }
}

impl EvidenceByteSource for TestByteSource {
    fn source_ref(&self) -> EvidenceSourceRef {
        self.source_ref.clone()
    }

    fn len(&self) -> EvidenceSourceResult<u64> {
        Ok(self.declared_len)
    }

    fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
        if offset > self.declared_len {
            return Err(EvidenceSourceError::InvalidRange {
                source_id: self.source_ref.display_id(),
                offset,
                size: self.declared_len,
            });
        }

        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(Vec::new());
        }
        let read_size = size.min(self.max_chunk);
        let end = start.saturating_add(read_size).min(self.data.len());
        Ok(self.data[start..end].to_vec())
    }
}

#[test]
fn binary_artifact_metadata_from_info_flattens_driver_analysis() {
    let mut version_info = BTreeMap::new();
    version_info.insert("CompanyName".to_string(), "Contoso Driver Labs".to_string());
    version_info.insert("OriginalFilename".to_string(), "contosoflt.sys".to_string());

    let info = BinaryInfo {
        path: "case.ad1:/Windows/System32/drivers/contosoflt.sys".to_string(),
        format: BinaryFormat::PE64,
        architecture: "x86_64".to_string(),
        is_64bit: true,
        entry_point: Some(0x140001000),
        imports: vec![crate::viewer::document::binary::ImportInfo {
            library: "fltmgr.sys".to_string(),
            functions: vec!["FltRegisterFilter".to_string()],
            function_count: 1,
        }],
        exports: vec![crate::viewer::document::binary::ExportInfo {
            name: "DriverEntry".to_string(),
            ordinal: None,
            address: 0x1000,
        }],
        sections: vec![crate::viewer::document::binary::SectionInfo {
            name: ".text".to_string(),
            virtual_address: 0x1000,
            virtual_size: 0x2000,
            raw_size: 0x2000,
            characteristics: "0x60000020".to_string(),
            characteristics_detail: vec![
                "contains-code".to_string(),
                "executable".to_string(),
                "readable".to_string(),
            ],
            entropy: Some(7.812),
        }],
        strings: vec![
            "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt".to_string(),
            "\\Registry\\Machine\\System\\ControlSet001\\Services\\legacyflt\\Parameters"
                .to_string(),
            "\\Device\\ContosoFilter".to_string(),
            "\\DosDevices\\ContosoFilter".to_string(),
            r"C:\agent\_work\drivers\contosoflt\objfre\amd64\contosoflt.pdb".to_string(),
            "https://drivers.example.test/support".to_string(),
            "{12345678-9abc-def0-1234-56789abcdef0}".to_string(),
            r"System\CurrentControlSet\Services\contosoflt\Security".to_string(),
        ],
        file_size: 4096,
        pe_timestamp: Some(1_717_260_000),
        pe_checksum: Some(0x1234abcd),
        pe_subsystem: Some("Native".to_string()),
        pe_linker_version: Some("14.38".to_string()),
        pe_os_version: Some("10.0".to_string()),
        pe_image_version: Some("10.0".to_string()),
        pe_subsystem_version: Some("10.0".to_string()),
        pe_image_base: Some(0x140000000),
        pe_section_alignment: Some(4096),
        pe_file_alignment: Some(512),
        pe_size_of_image: Some(32768),
        pe_size_of_headers: Some(1024),
        pe_dll_characteristics: Some("0x2140".to_string()),
        pe_dll_characteristics_detail: vec![
            "dynamic-base".to_string(),
            "nx-compatible".to_string(),
            "wdm-driver".to_string(),
        ],
        pe_certificate_table_size: Some(4096),
        pe_is_driver: true,
        pe_driver_type: Some("File system minifilter driver".to_string()),
        pe_driver_indicators: vec![
            "driver file extension".to_string(),
            "file-system filter driver APIs".to_string(),
        ],
        pe_version_info: version_info,
        macho_cpu_type: None,
        macho_filetype: None,
        linux_module_info: None,
        has_debug_info: false,
        is_stripped: true,
        has_code_signing: true,
    };

    let metadata = binary_artifact_metadata_from_info(&info);

    assert_eq!(
        metadata.get("binary.analysisStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("binary.format").map(String::as_str),
        Some("PE64")
    );
    assert_eq!(
        metadata.get("binary.entryPoint").map(String::as_str),
        Some("0x140001000")
    );
    assert_eq!(
        metadata.get("pe.linkerVersion").map(String::as_str),
        Some("14.38")
    );
    assert_eq!(
        metadata.get("pe.osVersion").map(String::as_str),
        Some("10.0")
    );
    assert_eq!(
        metadata.get("pe.imageBase").map(String::as_str),
        Some("0x140000000")
    );
    assert_eq!(
        metadata.get("pe.dllCharacteristics").map(String::as_str),
        Some("0x2140")
    );
    assert_eq!(
        metadata
            .get("pe.dllCharacteristicsDetail")
            .map(String::as_str),
        Some("dynamic-base; nx-compatible; wdm-driver")
    );
    assert_eq!(
        metadata.get("pe.certificateTableSize").map(String::as_str),
        Some("4096")
    );
    assert_eq!(
        metadata.get("pe.isDriver").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata.get("pe.driverType").map(String::as_str),
        Some("File system minifilter driver")
    );
    assert_eq!(
        metadata.get("binary.importLibraries").map(String::as_str),
        Some("fltmgr.sys")
    );
    assert_eq!(
        metadata.get("binary.exports").map(String::as_str),
        Some("DriverEntry")
    );
    assert_eq!(
        metadata
            .get("binary.sectionCharacteristics")
            .map(String::as_str),
        Some(".text=contains-code,executable,readable")
    );
    assert_eq!(
        metadata
            .get("binary.executableSections")
            .map(String::as_str),
        Some(".text")
    );
    assert_eq!(
        metadata.get("binary.maxSectionEntropy").map(String::as_str),
        Some("7.812")
    );
    assert_eq!(
        metadata
            .get("binary.highEntropySections")
            .map(String::as_str),
        Some(".text=7.812")
    );
    assert_eq!(
        metadata.get("binary.stringCount").map(String::as_str),
        Some("8")
    );
    assert_eq!(
            metadata.get("binary.strings").map(String::as_str),
            Some(
                "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt; \\Registry\\Machine\\System\\ControlSet001\\Services\\legacyflt\\Parameters; \\Device\\ContosoFilter; \\DosDevices\\ContosoFilter; C:\\agent\\_work\\drivers\\contosoflt\\objfre\\amd64\\contosoflt.pdb; https://drivers.example.test/support; {12345678-9abc-def0-1234-56789abcdef0}; System\\CurrentControlSet\\Services\\contosoflt\\Security"
            )
        );
    assert_eq!(
        metadata.get("pe.driverServiceNames").map(String::as_str),
        Some("contosoflt; legacyflt")
    );
    assert_eq!(
        metadata.get("pe.driverDeviceNames").map(String::as_str),
        Some("ContosoFilter")
    );
    assert_eq!(
        metadata.get("pe.driverDosDeviceNames").map(String::as_str),
        Some("ContosoFilter")
    );
    assert_eq!(
        metadata.get("pe.driverRegistryPaths").map(String::as_str),
        Some(
            r"Registry\Machine\System\CurrentControlSet\Services\contosoflt; Registry\Machine\System\ControlSet001\Services\legacyflt\Parameters; System\CurrentControlSet\Services\contosoflt\Security"
        )
    );
    assert_eq!(
        metadata.get("pe.driverPdbPaths").map(String::as_str),
        Some(r"C:\agent\_work\drivers\contosoflt\objfre\amd64\contosoflt.pdb")
    );
    assert_eq!(
        metadata.get("pe.driverUrls").map(String::as_str),
        Some("https://drivers.example.test/support")
    );
    assert_eq!(
        metadata.get("pe.driverGuids").map(String::as_str),
        Some("{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
    );
    assert_eq!(
        metadata.get("pe.version.CompanyName").map(String::as_str),
        Some("Contoso Driver Labs")
    );
}

#[test]
fn image_artifact_metadata_from_exif_flattens_forensic_fields() {
    let info = ExifMetadata {
        path: "case.ad1:/DCIM/IMG_0001.JPG".to_string(),
        make: Some("Canon".to_string()),
        model: Some("EOS R5".to_string()),
        software: Some("Digital Photo Professional".to_string()),
        lens_model: Some("RF24-70mm F2.8 L IS USM".to_string()),
        exposure_time: Some("1/125".to_string()),
        f_number: Some("f/2.8".to_string()),
        iso: Some(400),
        focal_length: Some("35 mm".to_string()),
        flash: Some("No flash".to_string()),
        date_time_original: Some("2026:07:04 12:34:56".to_string()),
        date_time_digitized: Some("2026:07:04 12:34:57".to_string()),
        date_time: Some("2026:07:04 12:35:00".to_string()),
        gps_timestamp: Some("20:34:56".to_string()),
        gps: Some(
            crate::viewer::document::exif::GpsCoordinates::new(61.2176, -149.8997)
                .with_altitude(31.5),
        ),
        width: Some(8192),
        height: Some(5464),
        orientation: Some(1),
        color_space: Some("sRGB".to_string()),
        image_unique_id: Some("unique-image-id".to_string()),
        owner_name: Some("Investigator".to_string()),
        serial_number: Some("CAM123456".to_string()),
        raw_tags: vec![
            ("Make".to_string(), "Canon".to_string()),
            ("Model".to_string(), "EOS R5".to_string()),
        ],
    };

    let metadata = image_artifact_metadata_from_exif(&info);

    assert_eq!(
        metadata.get("exif.analysisStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(metadata.get("exif.make").map(String::as_str), Some("Canon"));
    assert_eq!(
        metadata.get("exif.model").map(String::as_str),
        Some("EOS R5")
    );
    assert_eq!(metadata.get("exif.iso").map(String::as_str), Some("400"));
    assert_eq!(
        metadata.get("exif.dateTimeOriginal").map(String::as_str),
        Some("2026:07:04 12:34:56")
    );
    assert_eq!(
        metadata.get("exif.gpsLatitude").map(String::as_str),
        Some("61.2176")
    );
    assert_eq!(
        metadata.get("exif.gpsLongitude").map(String::as_str),
        Some("-149.8997")
    );
    assert_eq!(
        metadata.get("exif.serialNumber").map(String::as_str),
        Some("CAM123456")
    );
    assert_eq!(
        metadata.get("exif.rawTagCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("exif.rawTags").map(String::as_str),
        Some("Make=Canon; Model=EOS R5")
    );
}

#[test]
fn binary_artifact_metadata_extracts_linux_kernel_module_strings() {
    let info = BinaryInfo {
        path: "case.e01:/lib/modules/6.8.0/kernel/drivers/usb/contoso_sensor.ko".to_string(),
        format: BinaryFormat::ELF64,
        architecture: "x86_64".to_string(),
        is_64bit: true,
        entry_point: None,
        imports: vec![],
        exports: vec![],
        sections: vec![],
        strings: vec![
            "name=contoso_sensor".to_string(),
            "version=1.2.3".to_string(),
            "license=GPL".to_string(),
            "author=Contoso Driver Labs".to_string(),
            "description=Contoso USB sensor driver".to_string(),
            "alias=usb:v1234p5678d*dc*dsc*dp*ic*isc*ip*in*".to_string(),
            "depends=usbcore,industrialio".to_string(),
            "firmware=contoso/sensor.bin".to_string(),
            "vermagic=6.8.0-31-generic SMP preempt mod_unload modversions".to_string(),
            "signer=Secure Boot Module Signature key".to_string(),
            "sig_key=AA:BB:CC:DD".to_string(),
            "sig_hashalgo=sha256".to_string(),
        ],
        file_size: 8192,
        pe_timestamp: None,
        pe_checksum: None,
        pe_subsystem: None,
        pe_linker_version: None,
        pe_os_version: None,
        pe_image_version: None,
        pe_subsystem_version: None,
        pe_image_base: None,
        pe_section_alignment: None,
        pe_file_alignment: None,
        pe_size_of_image: None,
        pe_size_of_headers: None,
        pe_dll_characteristics: None,
        pe_dll_characteristics_detail: vec![],
        pe_certificate_table_size: None,
        pe_is_driver: false,
        pe_driver_type: None,
        pe_driver_indicators: vec![],
        pe_version_info: BTreeMap::new(),
        macho_cpu_type: None,
        macho_filetype: None,
        linux_module_info: None,
        has_debug_info: false,
        is_stripped: true,
        has_code_signing: false,
    };

    let metadata = binary_artifact_metadata_from_info(&info);

    assert_eq!(
        metadata.get("linux.moduleDetected").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata.get("linux.moduleNames").map(String::as_str),
        Some("contoso_sensor")
    );
    assert_eq!(
        metadata.get("linux.moduleVersions").map(String::as_str),
        Some("1.2.3")
    );
    assert_eq!(
        metadata.get("linux.moduleLicenses").map(String::as_str),
        Some("GPL")
    );
    assert_eq!(
        metadata.get("linux.moduleAuthors").map(String::as_str),
        Some("Contoso Driver Labs")
    );
    assert_eq!(
        metadata.get("linux.moduleDescriptions").map(String::as_str),
        Some("Contoso USB sensor driver")
    );
    assert_eq!(
        metadata.get("linux.moduleAliases").map(String::as_str),
        Some("usb:v1234p5678d*dc*dsc*dp*ic*isc*ip*in*")
    );
    assert_eq!(
        metadata.get("linux.moduleDependencies").map(String::as_str),
        Some("usbcore; industrialio")
    );
    assert_eq!(
        metadata.get("linux.moduleFirmware").map(String::as_str),
        Some("contoso/sensor.bin")
    );
    assert_eq!(
        metadata.get("linux.moduleVermagic").map(String::as_str),
        Some("6.8.0-31-generic SMP preempt mod_unload modversions")
    );
    assert_eq!(
        metadata.get("linux.moduleSigners").map(String::as_str),
        Some("Secure Boot Module Signature key")
    );
    assert_eq!(
        metadata.get("linux.moduleSignatures").map(String::as_str),
        Some("sig_key=AA:BB:CC:DD; sig_hashalgo=sha256")
    );
}

#[test]
fn linux_kernel_module_metadata_only_triggers_for_ko_paths() {
    assert!(is_linux_kernel_module_path("/lib/modules/example.ko"));
    assert!(is_linux_kernel_module_path(r"C:\case\modules\example.ko"));
    assert!(!is_linux_kernel_module_path("/usr/bin/example"));

    let values = linux_kernel_module_metadata_from_strings(&[
        "license=GPL".to_string(),
        "depends=usbcore, industrialio".to_string(),
        "unrelated=value".to_string(),
    ]);
    assert!(values.has_values());
    assert_eq!(values.licenses, vec!["GPL".to_string()]);
    assert_eq!(
        values.dependencies,
        vec!["usbcore".to_string(), "industrialio".to_string()]
    );
}

#[test]
fn is_image_artifact_matches_common_image_extensions_and_mime() {
    let mut artifact = NormalizedArtifact {
        id: "artifact_image".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "photo.jpg".to_string(),
        },
        source_id: "photo.jpg".to_string(),
        name: "photo.jpg".to_string(),
        extension: Some("jpg".to_string()),
        size: 1024,
        mime_type: None,
        type_description: "JPEG Image".to_string(),
        category: "unknown".to_string(),
        confidence: "medium".to_string(),
        is_text: false,
        content_preview: None,
        metadata: BTreeMap::new(),
    };

    assert!(is_image_artifact(&artifact));

    artifact.extension = Some("TIF".to_string());
    assert!(is_image_artifact(&artifact));

    artifact.extension = None;
    artifact.mime_type = Some("image/png".to_string());
    assert!(is_image_artifact(&artifact));

    artifact.mime_type = Some("application/octet-stream".to_string());
    artifact.category = "image".to_string();
    assert!(is_image_artifact(&artifact));
}

#[test]
fn is_binary_artifact_matches_driver_extension_even_when_magic_is_unknown() {
    for extension in ["sys", "SYS", "ko", "KO", "kext"] {
        let name = format!("example.{extension}");
        let path = format!("/case/{name}");
        let artifact = NormalizedArtifact {
            id: format!("artifact_{extension}"),
            source_ref: EvidenceSourceRef::LocalFile { path: path.clone() },
            source_id: path,
            name,
            extension: Some(extension.to_string()),
            size: 1024,
            mime_type: None,
            type_description: "Unknown".to_string(),
            category: "unknown".to_string(),
            confidence: "low".to_string(),
            is_text: false,
            content_preview: None,
            metadata: BTreeMap::new(),
        };

        assert!(is_binary_artifact(&artifact), "{extension}");
    }
}

#[test]
fn binary_driver_artifact_source_classifier_matches_driver_module_paths() {
    assert!(is_binary_driver_artifact_source(
        "/Windows/System32/drivers/ndis.sys"
    ));
    assert!(is_binary_driver_artifact_source(
        r"C:\Windows\System32\drivers\contosoflt.SYS"
    ));
    assert!(is_binary_driver_artifact_source(
        "/lib/modules/6.8.0/kernel/drivers/net/coretap.ko"
    ));
    assert!(is_binary_driver_artifact_source(
        "/usr/lib/modules/6.8.0/kernel/drivers/usb/sensor.ko"
    ));
    assert!(!is_binary_driver_artifact_source("/pagefile.sys"));
    assert!(!is_binary_driver_artifact_source(
        "/Users/alice/Documents/notes.sys"
    ));
    assert!(!is_binary_driver_artifact_source("/tmp/coretap.ko"));
    assert!(!is_binary_driver_artifact_source(
        "/Windows/System32/kernel32.dll"
    ));
}

#[test]
fn is_sqlite_artifact_matches_uppercase_database_extensions() {
    let artifact = NormalizedArtifact {
        id: "artifact_db".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "/case/state.DB".to_string(),
        },
        source_id: "/case/state.DB".to_string(),
        name: "state.DB".to_string(),
        extension: Some("DB".to_string()),
        size: 1024,
        mime_type: None,
        type_description: "Unknown".to_string(),
        category: "unknown".to_string(),
        confidence: "low".to_string(),
        is_text: false,
        content_preview: None,
        metadata: BTreeMap::new(),
    };

    assert!(is_sqlite_artifact(&artifact));
}

#[test]
fn normalized_to_db_artifact_preserves_core_fields() {
    let artifact = NormalizedArtifact {
        id: "artifact-1".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "/case/a.txt".to_string(),
        },
        source_id: "/case/a.txt".to_string(),
        name: "a.txt".to_string(),
        extension: Some("txt".to_string()),
        size: 42,
        mime_type: Some("text/plain".to_string()),
        type_description: "Plain Text".to_string(),
        category: "text".to_string(),
        confidence: "high".to_string(),
        is_text: true,
        content_preview: Some("hello".to_string()),
        metadata: BTreeMap::from([("k".to_string(), "v".to_string())]),
    };

    let record = normalized_to_db_artifact(
        &artifact,
        Some("ev-1".to_string()),
        "test-extractor".to_string(),
    )
    .unwrap();

    assert_eq!(record.id, "artifact-1");
    assert_eq!(record.evidence_file_id.as_deref(), Some("ev-1"));
    assert_eq!(record.source_id, "/case/a.txt");
    assert_eq!(record.category, "text");
    assert_eq!(record.extractor, "test-extractor");
    assert!(record.source_ref_json.contains("localFile"));
    assert!(record.metadata_json.unwrap().contains("\"k\":\"v\""));
}

#[test]
fn system_identity_metadata_extracts_linux_os_release() {
    let metadata = system_identity_metadata_from_bytes(
        "/mnt/image/etc/os-release",
        br#"NAME="Ubuntu"
VERSION_ID="24.04"
VERSION="24.04.2 LTS (Noble Numbat)"
ID=ubuntu
PRETTY_NAME="Ubuntu 24.04.2 LTS"
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.osName").map(String::as_str),
        Some("Ubuntu")
    );
    assert_eq!(
        metadata.get("system.osVersion").map(String::as_str),
        Some("24.04")
    );
    assert_eq!(
        metadata.get("system.osId").map(String::as_str),
        Some("ubuntu")
    );
    assert_eq!(
        metadata.get("system.osPrettyName").map(String::as_str),
        Some("Ubuntu 24.04.2 LTS")
    );
}

#[test]
fn system_identity_metadata_extracts_linux_dmi_values() {
    let serial =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/product_serial", b"ABC123\n");
    let uuid = system_identity_metadata_from_bytes(
        "/image/sys/devices/virtual/dmi/id/product_uuid",
        b"00112233-4455-6677-8899-aabbccddeeff\n",
    );
    let vendor =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/sys_vendor", b"Dell Inc.\n");
    let product_version =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/product_version", b"01\n");
    let product_family = system_identity_metadata_from_bytes(
        "/image/sys/class/dmi/id/product_family",
        b"Precision\n",
    );
    let product_sku =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/product_sku", b"SKU-42\n");
    let board_asset_tag = system_identity_metadata_from_bytes(
        "/image/sys/class/dmi/id/board_asset_tag",
        b"BOARD-ASSET\n",
    );
    let board_vendor =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/board_vendor", b"Dell Inc.\n");
    let board_serial =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/board_serial", b"BOARD123\n");
    let chassis_asset_tag = system_identity_metadata_from_bytes(
        "/image/sys/class/dmi/id/chassis_asset_tag",
        b"CHASSIS-ASSET\n",
    );
    let chassis_serial =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/chassis_serial", b"CHS123\n");
    let bios_date =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/bios_date", b"05/01/2026\n");
    let bios_release =
        system_identity_metadata_from_bytes("/image/sys/class/dmi/id/bios_release", b"1.32\n");

    assert_eq!(
        serial.get("system.serialNumber").map(String::as_str),
        Some("ABC123")
    );
    assert_eq!(
        uuid.get("system.hardwareUuid").map(String::as_str),
        Some("00112233-4455-6677-8899-aabbccddeeff")
    );
    assert_eq!(
        uuid.get("system.uuid").map(String::as_str),
        Some("00112233-4455-6677-8899-aabbccddeeff")
    );
    assert_eq!(
        vendor.get("system.manufacturer").map(String::as_str),
        Some("Dell Inc.")
    );
    assert_eq!(
        product_version
            .get("system.productVersion")
            .map(String::as_str),
        Some("01")
    );
    assert_eq!(
        product_family.get("system.family").map(String::as_str),
        Some("Precision")
    );
    assert_eq!(
        product_sku.get("system.sku").map(String::as_str),
        Some("SKU-42")
    );
    assert_eq!(
        product_sku.get("system.productSku").map(String::as_str),
        Some("SKU-42")
    );
    assert_eq!(
        board_asset_tag
            .get("system.boardAssetTag")
            .map(String::as_str),
        Some("BOARD-ASSET")
    );
    assert_eq!(
        board_vendor.get("system.boardVendor").map(String::as_str),
        Some("Dell Inc.")
    );
    assert_eq!(
        board_serial.get("system.boardSerial").map(String::as_str),
        Some("BOARD123")
    );
    assert_eq!(
        board_serial
            .get("system.boardSerialNumber")
            .map(String::as_str),
        Some("BOARD123")
    );
    assert_eq!(
        chassis_asset_tag
            .get("system.chassisAssetTag")
            .map(String::as_str),
        Some("CHASSIS-ASSET")
    );
    assert_eq!(
        chassis_serial
            .get("system.chassisSerial")
            .map(String::as_str),
        Some("CHS123")
    );
    assert_eq!(
        bios_date.get("system.biosDate").map(String::as_str),
        Some("05/01/2026")
    );
    assert_eq!(
        bios_release.get("system.biosRelease").map(String::as_str),
        Some("1.32")
    );
}

#[test]
fn system_identity_metadata_extracts_timezone_file() {
    let metadata =
        system_identity_metadata_from_bytes("/image/etc/timezone", b"America/Anchorage\n");

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.timeZone").map(String::as_str),
        Some("America/Anchorage")
    );
}

#[test]
fn system_identity_metadata_extracts_zoneinfo_localtime_target() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/localtime",
        b"/usr/share/zoneinfo/America/Anchorage\n",
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.timeZone").map(String::as_str),
        Some("America/Anchorage")
    );
}

#[test]
fn system_identity_metadata_extracts_tzif_localtime() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/localtime",
        &minimal_tzif_v2(b"AKST\0AKDT\0", b"AKST9AKDT,M3.2.0,M11.1.0"),
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.timeZoneFormat").map(String::as_str),
        Some("TZif")
    );
    assert_eq!(
        metadata
            .get("system.timeZoneFileVersion")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.timeZoneRule").map(String::as_str),
        Some("AKST9AKDT,M3.2.0,M11.1.0")
    );
    assert_eq!(
        metadata
            .get("system.timeZoneAbbreviations")
            .map(String::as_str),
        Some("AKST; AKDT")
    );
}

fn minimal_tzif_v2(abbreviations: &[u8], posix_rule: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    let counts = TzifHeaderCounts {
        type_count: 1,
        char_count: abbreviations.len() as u32,
        ..TzifHeaderCounts::default()
    };
    append_tzif_header(&mut data, b'2', counts);
    data.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    data.extend_from_slice(abbreviations);
    append_tzif_header(&mut data, b'2', counts);
    data.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    data.extend_from_slice(abbreviations);
    data.push(b'\n');
    data.extend_from_slice(posix_rule);
    data.push(b'\n');
    data
}

#[derive(Clone, Copy, Default)]
struct TzifHeaderCounts {
    ttisgmt_count: u32,
    ttisstd_count: u32,
    leap_count: u32,
    time_count: u32,
    type_count: u32,
    char_count: u32,
}

fn append_tzif_header(data: &mut Vec<u8>, version: u8, counts: TzifHeaderCounts) {
    data.extend_from_slice(b"TZif");
    data.push(version);
    data.extend_from_slice(&[0; 15]);
    for value in [
        counts.ttisgmt_count,
        counts.ttisstd_count,
        counts.leap_count,
        counts.time_count,
        counts.type_count,
        counts.char_count,
    ] {
        data.extend_from_slice(&value.to_be_bytes());
    }
}

#[test]
fn system_identity_metadata_extracts_linux_machine_info() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/machine-info",
        br#"PRETTY_HOSTNAME="Evidence Workstation"
ICON_NAME=computer-desktop
CHASSIS=desktop
DEPLOYMENT=lab
LOCATION="Forensic Bench 2"
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.prettyHostname").map(String::as_str),
        Some("Evidence Workstation")
    );
    assert_eq!(
        metadata.get("system.chassis").map(String::as_str),
        Some("desktop")
    );
    assert_eq!(
        metadata.get("system.deployment").map(String::as_str),
        Some("lab")
    );
    assert_eq!(
        metadata.get("system.location").map(String::as_str),
        Some("Forensic Bench 2")
    );
}

#[test]
fn system_identity_metadata_extracts_linux_cpuinfo() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/proc/cpuinfo",
        br#"processor   : 0
vendor_id   : GenuineIntel
cpu cores   : 4
model name  : Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz
flags       : fpu vme de pse tsc msr pae mce cx8 apic sep

processor   : 1
vendor_id   : GenuineIntel
cpu cores   : 4
model name  : Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz
flags       : fpu vme de pse tsc msr pae mce cx8 apic sep
"#,
    );

    assert_eq!(
        metadata
            .get("system.hardwareInventorySource")
            .map(String::as_str),
        Some("linux-cpuinfo")
    );
    assert_eq!(
        metadata
            .get("system.cpuLogicalProcessorCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.cpuModels").map(String::as_str),
        Some("Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz")
    );
    assert_eq!(
        metadata.get("system.cpuVendors").map(String::as_str),
        Some("GenuineIntel")
    );
    assert_eq!(
        metadata.get("system.cpuCoreCounts").map(String::as_str),
        Some("4")
    );
    assert!(metadata
        .get("system.cpuFeatures")
        .is_some_and(|value| value.contains("tsc")));
}

#[test]
fn system_identity_metadata_extracts_linux_meminfo() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/proc/meminfo",
        br#"MemTotal:       16384256 kB
MemFree:         1234567 kB
"#,
    );

    assert_eq!(
        metadata
            .get("system.hardwareInventorySource")
            .map(String::as_str),
        Some("linux-meminfo")
    );
    assert_eq!(
        metadata.get("system.memoryTotalKiB").map(String::as_str),
        Some("16384256")
    );
    assert_eq!(
        metadata.get("system.memoryTotalBytes").map(String::as_str),
        Some("16777478144")
    );
}

#[test]
fn system_identity_metadata_extracts_dmidecode_hardware_inventory() {
    let metadata = system_identity_metadata_from_bytes(
        "/case/reports/dmidecode.txt",
        br#"System Information
        Manufacturer: Dell Inc.
        Product Name: Precision 7780
        Version: 01
        Serial Number: ABC1234
        UUID: 00112233-4455-6677-8899-aabbccddeeff
        SKU Number: SKU-7780
        Family: Precision

Base Board Information
        Manufacturer: Dell Inc.
        Product Name: 0TEST1
        Version: A00
        Serial Number: BOARD123
        Asset Tag: BOARD-ASSET

BIOS Information
        Vendor: Dell Inc.
        Version: 1.12.0
        Release Date: 05/01/2026

Chassis Information
        Manufacturer: Dell Inc.
        Type: Laptop
        Serial Number: CHS123
        Asset Tag: CHASSIS-ASSET
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.hardwareInventorySource")
            .map(String::as_str),
        Some("dmidecode")
    );
    assert_eq!(
        metadata.get("system.manufacturer").map(String::as_str),
        Some("Dell Inc.")
    );
    assert_eq!(
        metadata.get("system.model").map(String::as_str),
        Some("Precision 7780")
    );
    assert_eq!(
        metadata.get("system.serialNumber").map(String::as_str),
        Some("ABC1234")
    );
    assert_eq!(
        metadata.get("system.hardwareUuid").map(String::as_str),
        Some("00112233-4455-6677-8899-aabbccddeeff")
    );
    assert_eq!(
        metadata.get("system.sku").map(String::as_str),
        Some("SKU-7780")
    );
    assert_eq!(
        metadata.get("system.boardName").map(String::as_str),
        Some("0TEST1")
    );
    assert_eq!(
        metadata.get("system.boardSerial").map(String::as_str),
        Some("BOARD123")
    );
    assert_eq!(
        metadata.get("system.biosVersion").map(String::as_str),
        Some("1.12.0")
    );
    assert_eq!(
        metadata.get("system.chassisType").map(String::as_str),
        Some("Laptop")
    );
    assert_eq!(
        metadata.get("system.chassisSerial").map(String::as_str),
        Some("CHS123")
    );
}

#[test]
fn system_identity_metadata_extracts_lshw_hardware_inventory() {
    let metadata = system_identity_metadata_from_bytes(
        "/case/inventory/lshw.txt",
        br#"evidence-host
    description: Notebook
    product: ThinkPad P1 Gen 6
    vendor: LENOVO
    version: ThinkPad P1 Gen 6
    serial: PF4TEST
    *-core
         description: Motherboard
         product: 21FVCTO1WW
         vendor: LENOVO
         version: SDK0T76530 WIN
         serial: L1HFTEST
       *-firmware
            description: BIOS
            vendor: LENOVO
            version: N3JET99W
            date: 04/04/2026
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.hardwareInventorySource")
            .map(String::as_str),
        Some("lshw")
    );
    assert_eq!(
        metadata.get("system.manufacturer").map(String::as_str),
        Some("LENOVO")
    );
    assert_eq!(
        metadata.get("system.model").map(String::as_str),
        Some("ThinkPad P1 Gen 6")
    );
    assert_eq!(
        metadata.get("system.serialNumber").map(String::as_str),
        Some("PF4TEST")
    );
    assert_eq!(
        metadata.get("system.boardName").map(String::as_str),
        Some("21FVCTO1WW")
    );
    assert_eq!(
        metadata.get("system.boardSerial").map(String::as_str),
        Some("L1HFTEST")
    );
    assert_eq!(
        metadata.get("system.biosVendor").map(String::as_str),
        Some("LENOVO")
    );
    assert_eq!(
        metadata.get("system.biosVersion").map(String::as_str),
        Some("N3JET99W")
    );
}

#[test]
fn system_identity_metadata_extracts_dbus_machine_id_and_locale() {
    let dbus = system_identity_metadata_from_bytes(
        "/image/var/lib/dbus/machine-id",
        b"0123456789abcdef0123456789abcdef\n",
    );
    let locale = system_identity_metadata_from_bytes(
        "/image/etc/default/locale",
        b"LANG=en_US.UTF-8\nLANGUAGE=en_US:en\nLC_TIME=en_GB.UTF-8\n",
    );

    assert_eq!(
        dbus.get("system.machineId").map(String::as_str),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(
        dbus.get("system.machineIdSource").map(String::as_str),
        Some("dbus-machine-id")
    );
    assert_eq!(
        locale.get("system.locale").map(String::as_str),
        Some("en_US.UTF-8")
    );
    assert_eq!(
        locale.get("system.language").map(String::as_str),
        Some("en_US:en")
    );
    assert_eq!(
        locale.get("system.localeTime").map(String::as_str),
        Some("en_GB.UTF-8")
    );
}

#[test]
fn system_identity_metadata_extracts_mount_table() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/fstab",
        br#"# /etc/fstab
UUID=root-uuid / ext4 defaults 0 1
/dev/disk/by-label/Case\040Data /mnt/case\040data xfs ro,nosuid 0 0
tmpfs /run tmpfs rw,nosuid,nodev 0 0
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.rootDevice").map(String::as_str),
        Some("UUID=root-uuid")
    );
    assert_eq!(
        metadata.get("system.mountCount").map(String::as_str),
        Some("3")
    );
    let mounts = metadata
        .get("system.mounts")
        .expect("mount descriptions are captured");
    assert!(mounts.contains("UUID=root-uuid on / (ext4, defaults)"));
    assert!(mounts.contains("/dev/disk/by-label/Case Data on /mnt/case data (xfs, ro,nosuid)"));
}

#[test]
fn system_identity_metadata_extracts_debian_network_interfaces() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/network/interfaces",
        br#"# primary interface
auto lo eth0
iface lo inet loopback
iface eth0 inet static
    address 192.168.10.5/24
    gateway 192.168.10.1
    dns-nameservers 1.1.1.1 8.8.8.8
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("debian-interfaces")
    );
    assert!(metadata
        .get("system.networkInterfaces")
        .is_some_and(|value| value.contains("eth0")));
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("192.168.10.5/24")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("192.168.10.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("1.1.1.1; 8.8.8.8")
    );
}

#[test]
fn system_identity_metadata_extracts_ifcfg_network_config() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/sysconfig/network-scripts/ifcfg-ens192",
        br#"DEVICE=ens192
BOOTPROTO=static
IPADDR=10.0.0.20
PREFIX=24
GATEWAY=10.0.0.1
DNS1=9.9.9.9
DNS2=149.112.112.112
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("ifcfg")
    );
    assert_eq!(
        metadata.get("system.networkInterfaces").map(String::as_str),
        Some("ens192")
    );
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("10.0.0.20/24")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("10.0.0.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("9.9.9.9; 149.112.112.112")
    );
    assert_eq!(
        metadata.get("system.networkMethods").map(String::as_str),
        Some("ens192:inet:static")
    );
}

#[test]
fn system_identity_metadata_extracts_netplan_network_config() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/netplan/01-netcfg.yaml",
        br#"network:
  version: 2
  ethernets:
    ens18:
      dhcp4: false
      addresses: [172.16.1.5/24]
      gateway4: 172.16.1.1
      nameservers:
        addresses: [1.1.1.1, 8.8.4.4]
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("netplan")
    );
    assert_eq!(
        metadata.get("system.networkInterfaces").map(String::as_str),
        Some("ens18")
    );
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("172.16.1.5/24")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("172.16.1.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("1.1.1.1; 8.8.4.4")
    );
}

#[test]
fn system_identity_metadata_extracts_resolver_config() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/resolv.conf",
        br#"# generated by NetworkManager
search corp.example.com lab.example.com
nameserver 10.10.0.2
nameserver 1.1.1.1
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("resolver")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("10.10.0.2; 1.1.1.1")
    );
    assert_eq!(
        metadata.get("system.dnsSearchDomains").map(String::as_str),
        Some("corp.example.com; lab.example.com")
    );
}

#[test]
fn system_identity_metadata_extracts_hosts_aliases() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/hosts",
        br#"127.0.0.1 localhost
10.10.0.25 workstation01 workstation01.corp.example.com
::1 localhost ip6-localhost
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("hosts")
    );
    let aliases = metadata
        .get("system.hostAliases")
        .expect("host aliases are captured");
    assert!(aliases.contains("127.0.0.1=localhost"));
    assert!(aliases.contains("10.10.0.25=workstation01,workstation01.corp.example.com"));
}

#[test]
fn system_identity_metadata_extracts_unix_passwd_accounts() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/passwd",
        b"root:x:0:0:root:/root:/bin/bash\n\
              daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\n\
              alice:x:1000:1000:Alice Analyst:/home/alice:/bin/bash\n\
              bob:x:1001:1001:Bob User:/home/bob:/bin/zsh\n",
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("unix-passwd")
    );
    assert_eq!(
        metadata.get("system.localUserCount").map(String::as_str),
        Some("4")
    );
    assert_eq!(
        metadata.get("system.regularUserCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.loginUserCount").map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata
            .get("system.rootAccountPresent")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata.get("system.userUidRange").map(String::as_str),
        Some("0-1001")
    );
    assert_eq!(
        metadata.get("system.regularUsers").map(String::as_str),
        Some("alice (Alice Analyst); bob (Bob User)")
    );
    assert_eq!(
        metadata.get("system.homeDirectories").map(String::as_str),
        Some("/root; /usr/sbin; /home/alice; /home/bob")
    );
    assert_eq!(
        metadata.get("system.loginShells").map(String::as_str),
        Some("/bin/bash; /bin/zsh")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_dslocal_user_safely() {
    let metadata = system_identity_metadata_from_bytes(
            "/private/var/db/dslocal/nodes/Default/users/alice.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>name</key><array><string>alice</string></array>
  <key>realname</key><array><string>Alice Analyst</string></array>
  <key>uid</key><array><string>501</string></array>
  <key>gid</key><array><string>20</string></array>
  <key>home</key><array><string>/Users/alice</string></array>
  <key>shell</key><array><string>/bin/zsh</string></array>
  <key>generateduid</key><array><string>AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE</string></array>
  <key>ShadowHashData</key><array><data>c2VjcmV0LWhhc2g=</data></array>
</dict>
</plist>"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("macos-dslocal-user")
    );
    assert_eq!(
        metadata.get("system.localUsers").map(String::as_str),
        Some("alice")
    );
    assert_eq!(
        metadata.get("system.regularUsers").map(String::as_str),
        Some("alice (Alice Analyst)")
    );
    assert_eq!(
        metadata.get("system.loginUsers").map(String::as_str),
        Some("alice (Alice Analyst)")
    );
    assert_eq!(
        metadata.get("system.homeDirectories").map(String::as_str),
        Some("/Users/alice")
    );
    assert_eq!(
        metadata.get("system.loginShells").map(String::as_str),
        Some("/bin/zsh")
    );
    assert_eq!(
        metadata.get("system.userGeneratedUids").map(String::as_str),
        Some("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")
    );
    assert!(!metadata
        .keys()
        .any(|key| key.to_ascii_lowercase().contains("hash")));
    assert!(!metadata.values().any(|value| value.contains("secret-hash")));
}

#[test]
fn system_identity_metadata_extracts_macos_dslocal_group_membership() {
    let metadata = system_identity_metadata_from_bytes(
            "/private/var/db/dslocal/nodes/Default/groups/admin.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>name</key><array><string>admin</string></array>
  <key>gid</key><array><string>80</string></array>
  <key>users</key><array><string>root</string><string>alice</string></array>
  <key>groupmembers</key><array>
    <string>FFFFFFFF-1111-2222-3333-444444444444</string>
    <string>AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE</string>
  </array>
</dict>
</plist>"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("macos-dslocal-group")
    );
    assert_eq!(
        metadata.get("system.localGroups").map(String::as_str),
        Some("admin:gid=80")
    );
    assert_eq!(
        metadata.get("system.groupMembers").map(String::as_str),
        Some("admin=root,alice")
    );
    assert_eq!(
        metadata.get("system.adminGroups").map(String::as_str),
        Some("admin:members=root,alice")
    );
    assert_eq!(
        metadata
            .get("system.groupGeneratedUids")
            .map(String::as_str),
        Some("FFFFFFFF-1111-2222-3333-444444444444; AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")
    );
}

#[test]
fn system_identity_metadata_extracts_unix_group_accounts() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/group",
        b"root:x:0:\nwheel:x:10:root,alice\nsudo:x:27:alice,bob\nusers:x:100:alice,bob\n",
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("unix-group")
    );
    assert_eq!(
        metadata.get("system.localGroupCount").map(String::as_str),
        Some("4")
    );
    assert_eq!(
        metadata.get("system.localGroups").map(String::as_str),
        Some("root:gid=0; wheel:gid=10; sudo:gid=27; users:gid=100")
    );
    assert_eq!(
        metadata.get("system.adminGroups").map(String::as_str),
        Some("wheel:members=root,alice; sudo:members=alice,bob")
    );
    assert_eq!(
        metadata.get("system.groupMembers").map(String::as_str),
        Some("wheel=root,alice; sudo=alice,bob; users=alice,bob")
    );
}

#[test]
fn system_identity_metadata_extracts_unix_shadow_safely() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/shadow",
        b"root:$6$salt$abcdef:19500:0:99999:7:::\n\
              alice:$y$j9T$salt$hash:19501:0:99999:7:::\n\
              bob:!:19502:0:99999:7:::\n\
              daemon:*:19503:0:99999:7:::\n\
              test::19504:0:99999:7:::\n",
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("unix-shadow")
    );
    assert_eq!(
        metadata.get("system.shadowEntryCount").map(String::as_str),
        Some("5")
    );
    assert_eq!(
        metadata
            .get("system.passwordHashUserCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata
            .get("system.passwordLockedUserCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.passwordDisabledUserCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.passwordEmptyUserCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("system.passwordHashUsers").map(String::as_str),
        Some("root; alice")
    );
    assert_eq!(
        metadata
            .get("system.passwordHashAlgorithms")
            .map(String::as_str),
        Some("sha512-crypt; yescrypt")
    );
    assert!(!metadata
        .values()
        .any(|value| value.contains("$6$salt") || value.contains("$y$j9T")));
}

#[test]
fn system_identity_metadata_extracts_unix_gshadow_accounts() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/gshadow",
        b"root:*::\nwheel:!:root:alice\nsudo:!:alice:bob,carol\nusers:!::alice,bob\n",
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("unix-gshadow")
    );
    assert_eq!(
        metadata.get("system.localGroupCount").map(String::as_str),
        Some("4")
    );
    assert_eq!(
        metadata.get("system.localGroups").map(String::as_str),
        Some("root; wheel; sudo; users")
    );
    assert_eq!(
        metadata.get("system.adminGroups").map(String::as_str),
        Some("wheel:admins=root; sudo:admins=alice")
    );
    assert_eq!(
        metadata.get("system.groupMembers").map(String::as_str),
        Some("wheel=alice; sudo=bob,carol; users=alice,bob")
    );
}

#[test]
fn system_identity_metadata_extracts_network_manager_profile() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/var/lib/NetworkManager/system-connections/Corp WiFi.nmconnection",
        br#"[connection]
id=Corp WiFi
uuid=11111111-2222-3333-4444-555555555555
type=wifi
interface-name=wlp2s0

[wifi]
ssid=CorpNet
mac-address=aa:bb:cc:dd:ee:ff

[ipv4]
method=manual
address1=192.168.50.25/24,192.168.50.1
dns=10.10.0.2;1.1.1.1;
dns-search=corp.example.com;
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("networkmanager")
    );
    assert_eq!(
        metadata.get("system.connectionIds").map(String::as_str),
        Some("Corp WiFi")
    );
    assert_eq!(
        metadata.get("system.connectionUuids").map(String::as_str),
        Some("11111111-2222-3333-4444-555555555555")
    );
    assert_eq!(
        metadata.get("system.networkInterfaces").map(String::as_str),
        Some("wlp2s0")
    );
    assert_eq!(
        metadata.get("system.wifiSsids").map(String::as_str),
        Some("CorpNet")
    );
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("192.168.50.25/24")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("192.168.50.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("10.10.0.2; 1.1.1.1")
    );
    assert_eq!(
        metadata.get("system.networkMethods").map(String::as_str),
        Some("wlp2s0:inet:manual")
    );
}

#[test]
fn system_identity_metadata_extracts_systemd_networkd_config() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/systemd/network/20-wired.network",
        br#"[Match]
Name=enp1s0

[Network]
Address=10.20.30.40/24
Gateway=10.20.30.1
DNS=10.20.30.2 1.1.1.1
Domains=corp.example.com lab.example.com
DHCP=ipv6
"#,
    );

    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("systemd-networkd")
    );
    assert_eq!(
        metadata.get("system.networkInterfaces").map(String::as_str),
        Some("enp1s0")
    );
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("10.20.30.40/24")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("10.20.30.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("10.20.30.2; 1.1.1.1")
    );
    assert_eq!(
        metadata.get("system.dnsSearchDomains").map(String::as_str),
        Some("corp.example.com; lab.example.com")
    );
    assert_eq!(
        metadata.get("system.networkMethods").map(String::as_str),
        Some("enp1s0:dhcp-ipv6")
    );
}

#[test]
fn system_identity_metadata_extracts_windows_wifi_profile() {
    let metadata = system_identity_metadata_from_bytes(
        "/ProgramData/Microsoft/Wlansvc/Profiles/Interfaces/{iface}/{profile}.xml",
        br#"<?xml version="1.0"?>
<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">
  <name>CorpNet Profile</name>
  <SSIDConfig>
    <SSID>
      <hex>436F72704E6574</hex>
      <name>CorpNet</name>
    </SSID>
  </SSIDConfig>
  <connectionType>ESS</connectionType>
  <connectionMode>auto</connectionMode>
  <MSM>
    <security>
      <authEncryption>
        <authentication>WPA2PSK</authentication>
        <encryption>AES</encryption>
        <useOneX>false</useOneX>
      </authEncryption>
    </security>
  </MSM>
</WLANProfile>
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.networkConfigType").map(String::as_str),
        Some("windows-wlan-profile")
    );
    assert_eq!(
        metadata.get("system.connectionIds").map(String::as_str),
        Some("CorpNet Profile")
    );
    assert_eq!(
        metadata.get("system.wifiSsids").map(String::as_str),
        Some("CorpNet")
    );
    assert_eq!(
        metadata.get("system.wifiAuthTypes").map(String::as_str),
        Some("WPA2PSK")
    );
    assert_eq!(
        metadata
            .get("system.wifiEncryptionTypes")
            .map(String::as_str),
        Some("AES")
    );
    assert_eq!(
        metadata
            .get("system.networkConnectionModes")
            .map(String::as_str),
        Some("auto")
    );
}

#[test]
fn system_identity_metadata_extracts_shell_history_summary() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/home/alice/.bash_history",
        br#"ls -la
sudo cat /etc/shadow
ssh admin@example.com
curl -O https://example.com/tool
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("activity.commandHistoryType")
            .map(String::as_str),
        Some("bash")
    );
    assert_eq!(
        metadata.get("activity.commandCount").map(String::as_str),
        Some("4")
    );
    assert_eq!(
        metadata
            .get("activity.networkCommandCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata
            .get("activity.privilegedCommandCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("activity.fileTransferCommandCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("activity.commandNames").map(String::as_str),
        Some("ls; sudo; ssh; curl")
    );
}

#[test]
fn system_identity_metadata_extracts_zsh_extended_history_summary() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/Users/alice/.zsh_history",
        br#": 1717260000:0;git status
: 1717260001:0;rsync -av /a /b
"#,
    );

    assert_eq!(
        metadata
            .get("activity.commandHistoryType")
            .map(String::as_str),
        Some("zsh")
    );
    assert_eq!(
        metadata.get("activity.commandCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata
            .get("activity.fileTransferCommandCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("activity.commandNames").map(String::as_str),
        Some("git; rsync")
    );
}

#[test]
fn system_identity_metadata_extracts_powershell_history_summary() {
    let metadata = system_identity_metadata_from_bytes(
            "/Users/Alice/AppData/Roaming/Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt",
            br#"Get-ChildItem C:\
Invoke-WebRequest https://example.com/payload -OutFile payload.bin
runas /user:Administrator cmd
"#,
        );

    assert_eq!(
        metadata
            .get("activity.commandHistoryType")
            .map(String::as_str),
        Some("powershell")
    );
    assert_eq!(
        metadata.get("activity.commandCount").map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata
            .get("activity.networkCommandCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("activity.privilegedCommandCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("activity.commandNames").map(String::as_str),
        Some("Get-ChildItem; Invoke-WebRequest; runas")
    );
}

#[test]
fn system_identity_metadata_extracts_iptables_rules() {
    let metadata = system_identity_metadata_from_bytes(
        "/image/etc/sysconfig/iptables",
        br#"# sample rules
*filter
:INPUT DROP [0:0]
:FORWARD DROP [0:0]
:OUTPUT ACCEPT [0:0]
-A INPUT -p tcp --dport 22 -j ACCEPT
-A INPUT -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT
COMMIT
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.firewallConfigType")
            .map(String::as_str),
        Some("iptables")
    );
    assert_eq!(
        metadata.get("system.firewallRuleCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.firewallTables").map(String::as_str),
        Some("filter")
    );
    assert_eq!(
        metadata.get("system.firewallPolicies").map(String::as_str),
        Some("INPUT:DROP; FORWARD:DROP; OUTPUT:ACCEPT")
    );
}

#[test]
fn system_identity_metadata_extracts_windows_firewall_log_summary() {
    let metadata = system_identity_metadata_from_bytes(
            "/Windows/System32/LogFiles/Firewall/pfirewall.log",
            br#"#Version: 1.5
#Fields: date time action protocol src-ip dst-ip src-port dst-port size tcpflags tcpsyn tcpack tcpwin icmptype icmpcode info path
2026-06-01 12:00:00 DROP TCP 10.0.0.5 10.0.0.10 51515 445 60 S 1 0 8192 - - - RECEIVE
2026-06-01 12:00:01 ALLOW UDP 10.0.0.5 8.8.8.8 51516 53 80 - - - - - - - SEND
"#,
        );

    assert_eq!(
        metadata
            .get("system.firewallConfigType")
            .map(String::as_str),
        Some("windows-firewall-log")
    );
    assert_eq!(
        metadata
            .get("system.firewallLogEntryCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata
            .get("system.firewallDroppedCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.firewallAllowedCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("system.firewallProtocols").map(String::as_str),
        Some("TCP; UDP")
    );
}

#[test]
fn system_identity_metadata_extracts_windows_setup_action_log_summary() {
    let metadata = system_identity_metadata_from_bytes(
        "/Windows/Panther/setupact.log",
        br#"2026-06-01 12:00:00, Info                  Setup build version: 10.0.26100.1
2026-06-01 12:00:01, Info                  Host OS version: 10.0.22631.3593
2026-06-01 12:00:02, Info                  ComputerName = DESKTOP-CASE01
2026-06-01 12:00:03, Info                  System Manufacturer: Dell Inc.
2026-06-01 12:00:04, Info                  System Product Name: Latitude 7420
2026-06-01 12:00:05, Info                  BIOS Version: 1.32.0
2026-06-01 12:00:06, Info                  Processor Architecture: amd64
"#,
    );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.setupLogType").map(String::as_str),
        Some("setup-action")
    );
    assert_eq!(
        metadata
            .get("system.setupComputerNames")
            .map(String::as_str),
        Some("DESKTOP-CASE01")
    );
    assert_eq!(
        metadata
            .get("system.setupHostOsVersions")
            .map(String::as_str),
        Some("10.0.22631.3593")
    );
    assert_eq!(
        metadata
            .get("system.setupBuildVersions")
            .map(String::as_str),
        Some("10.0.26100.1")
    );
    assert_eq!(
        metadata
            .get("system.setupManufacturers")
            .map(String::as_str),
        Some("Dell Inc.")
    );
    assert_eq!(
        metadata.get("system.setupModels").map(String::as_str),
        Some("Latitude 7420")
    );
    assert_eq!(
        metadata.get("system.setupBiosVersions").map(String::as_str),
        Some("1.32.0")
    );
    assert_eq!(
        metadata
            .get("system.setupArchitectures")
            .map(String::as_str),
        Some("amd64")
    );
}

#[test]
fn system_identity_metadata_extracts_windows_setupapi_device_log_summary() {
    let metadata = system_identity_metadata_from_bytes(
            "/Windows/INF/setupapi.dev.log",
            br#">>>  [Device Install (Hardware initiated) - PCI\VEN_8086&DEV_15F3&SUBSYS_00008086&REV_03]
     dvi:      Device Description: Intel(R) Ethernet Connection
     inf:      Provider: Intel
     inf:      Driver Version: 04/12/2024,1.2.3.4
     inf:      Original Inf Name: oem42.inf
<<<  Section end
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.setupLogType").map(String::as_str),
        Some("setupapi-dev")
    );
    assert_eq!(
        metadata
            .get("system.setupDeviceInstallCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.setupDeviceHardwareIds")
            .map(String::as_str),
        Some(r"PCI\VEN_8086&DEV_15F3&SUBSYS_00008086&REV_03")
    );
    assert_eq!(
        metadata
            .get("system.setupDeviceDescriptions")
            .map(String::as_str),
        Some("Intel(R) Ethernet Connection")
    );
    assert_eq!(
        metadata
            .get("system.setupDriverProviders")
            .map(String::as_str),
        Some("Intel")
    );
    assert_eq!(
        metadata
            .get("system.setupDriverVersions")
            .map(String::as_str),
        Some("04/12/2024,1.2.3.4")
    );
    assert_eq!(
        metadata.get("system.setupInfNames").map(String::as_str),
        Some("oem42.inf")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_system_version_plist() {
    let metadata = system_identity_metadata_from_bytes(
            "/System/Library/CoreServices/SystemVersion.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>ProductName</key><string>macOS</string>
  <key>ProductVersion</key><string>15.5</string>
  <key>ProductBuildVersion</key><string>24F74</string>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.osName").map(String::as_str),
        Some("macOS")
    );
    assert_eq!(
        metadata.get("system.osVersion").map(String::as_str),
        Some("15.5")
    );
    assert_eq!(
        metadata.get("system.osBuild").map(String::as_str),
        Some("24F74")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_hardware_identity_plist() {
    let metadata = system_identity_metadata_from_bytes(
            "/case/SystemProfiler/SPHardwareDataType.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>_items</key>
  <array>
    <dict>
      <key>machine_name</key><string>MacBook Pro</string>
      <key>machine_model</key><string>MacBookPro18,3</string>
      <key>serial_number</key><string>C02TEST12345</string>
      <key>platform_UUID</key><string>00000000-1111-2222-3333-444444444444</string>
      <key>boot_rom_version</key><string>11881.120.56</string>
      <key>smc_version_system</key><string>1.0f0</string>
      <key>cpu_type</key><string>Apple M1 Pro</string>
      <key>current_processor_speed</key><string>3.2 GHz</string>
    </dict>
  </array>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.model").map(String::as_str),
        Some("MacBook Pro")
    );
    assert_eq!(
        metadata.get("system.modelIdentifier").map(String::as_str),
        Some("MacBookPro18,3")
    );
    assert_eq!(
        metadata.get("system.serialNumber").map(String::as_str),
        Some("C02TEST12345")
    );
    assert_eq!(
        metadata.get("system.hardwareUuid").map(String::as_str),
        Some("00000000-1111-2222-3333-444444444444")
    );
    assert_eq!(
        metadata.get("system.bootRomVersion").map(String::as_str),
        Some("11881.120.56")
    );
    assert_eq!(
        metadata.get("system.smcVersion").map(String::as_str),
        Some("1.0f0")
    );
    assert_eq!(
        metadata.get("system.cpuType").map(String::as_str),
        Some("Apple M1 Pro")
    );
    assert_eq!(
        metadata.get("system.cpuSpeed").map(String::as_str),
        Some("3.2 GHz")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_kernel_extension_info_plist() {
    let metadata = system_identity_metadata_from_bytes(
            "/System/Library/Extensions/ContosoSensor.kext/Contents/Info.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>com.contoso.driver.Sensor</string>
  <key>CFBundleName</key><string>ContosoSensor</string>
  <key>CFBundleVersion</key><string>1.2.3</string>
  <key>CFBundleShortVersionString</key><string>1.2</string>
  <key>IOKitPersonalities</key>
  <dict>
    <key>Contoso Sensor Device</key>
    <dict>
      <key>IOClass</key><string>ContosoSensorDriver</string>
      <key>IOProviderClass</key><string>IOUSBHostInterface</string>
      <key>IONameMatch</key><string>contoso-sensor</string>
    </dict>
  </dict>
  <key>OSBundleLibraries</key>
  <dict>
    <key>com.apple.iokit.IOUSBHostFamily</key><string>1.2</string>
    <key>com.apple.kpi.libkern</key><string>20.0</string>
  </dict>
</dict>
</plist>"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionConfigType")
            .map(String::as_str),
        Some("macos-kext")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionIdentifiers")
            .map(String::as_str),
        Some("com.contoso.driver.Sensor")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionVersions")
            .map(String::as_str),
        Some("1.2.3; 1.2")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionPersonalityCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionPersonalities")
            .map(String::as_str),
        Some("Contoso Sensor Device")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionClasses")
            .map(String::as_str),
        Some("ContosoSensorDriver")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionProviderClasses")
            .map(String::as_str),
        Some("IOUSBHostInterface")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionMatches")
            .map(String::as_str),
        Some("contoso-sensor")
    );
    assert_eq!(
        metadata
            .get("system.kernelExtensionLibraries")
            .map(String::as_str),
        Some("com.apple.iokit.IOUSBHostFamily>=1.2; com.apple.kpi.libkern>=20.0")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_network_interfaces() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Preferences/SystemConfiguration/NetworkInterfaces.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Interfaces</key>
  <array>
    <dict>
      <key>BSD Name</key><string>en0</string>
      <key>IOMACAddress</key><data>ABEiM0RV</data>
      <key>SCNetworkInterfaceInfo</key>
      <dict>
        <key>UserDefinedName</key><string>Wi-Fi</string>
      </dict>
      <key>SCNetworkInterfaceType</key><string>IEEE80211</string>
    </dict>
    <dict>
      <key>BSD Name</key><string>en1</string>
      <key>IOMACAddress</key><data>ZneImaq7</data>
      <key>SCNetworkInterfaceType</key><string>Ethernet</string>
    </dict>
  </array>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.networkInterfaceCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.primaryMacAddress").map(String::as_str),
        Some("00:11:22:33:44:55")
    );
    assert_eq!(
        metadata.get("system.macAddresses").map(String::as_str),
        Some("00:11:22:33:44:55; 66:77:88:99:aa:bb")
    );
    assert!(metadata
        .get("system.networkInterfaces")
        .is_some_and(|value| value.contains("en0 (Wi-Fi, IEEE80211, 00:11:22:33:44:55)")));
}

#[test]
fn system_identity_metadata_extracts_macos_wifi_preferences() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Preferences/SystemConfiguration/com.apple.airport.preferences.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>KnownNetworks</key>
  <dict>
    <key>wifi.network.ssid.CorpNet</key>
    <dict>
      <key>SSIDString</key><string>CorpNet</string>
      <key>SecurityType</key><string>WPA2 Personal</string>
      <key>AutoJoin</key><true/>
      <key>LastConnected</key><date>2026-06-01T12:34:56Z</date>
    </dict>
    <key>wifi.network.ssid.Guest</key>
    <dict>
      <key>SSIDString</key><string>Guest</string>
      <key>SecurityType</key><string>Open</string>
      <key>AutoJoin</key><false/>
    </dict>
  </dict>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.wifiKnownNetworkCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.wifiSsids").map(String::as_str),
        Some("CorpNet; Guest")
    );
    assert_eq!(
        metadata.get("system.wifiSecurityTypes").map(String::as_str),
        Some("WPA2 Personal; Open")
    );
    assert_eq!(
        metadata.get("system.wifiAutoJoinSsids").map(String::as_str),
        Some("CorpNet")
    );
    assert_eq!(
        metadata.get("system.wifiLastConnected").map(String::as_str),
        Some("CorpNet=2026-06-01T12:34:56Z")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_known_networks_plist() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Preferences/com.apple.wifi.known-networks.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>KnownNetworks</key>
  <array>
    <dict>
      <key>SSID</key><data>Q2FzZUxhYg==</data>
      <key>SupportedSecurityTypes</key>
      <array>
        <string>WPA3 Personal</string>
        <string>WPA2 Personal</string>
      </array>
      <key>AutoLogin</key><true/>
    </dict>
  </array>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata
            .get("system.wifiKnownNetworkCount")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("system.wifiSsids").map(String::as_str),
        Some("CaseLab")
    );
    assert_eq!(
        metadata.get("system.wifiSecurityTypes").map(String::as_str),
        Some("WPA3 Personal; WPA2 Personal")
    );
    assert_eq!(
        metadata.get("system.wifiAutoJoinSsids").map(String::as_str),
        Some("CaseLab")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_firewall_preferences() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Preferences/com.apple.alf.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>globalstate</key><integer>1</integer>
  <key>stealthenabled</key><true/>
  <key>allowsignedenabled</key><false/>
  <key>loggingenabled</key><true/>
  <key>applications</key>
  <array>
    <dict><key>path</key><string>/Applications/Test.app</string></dict>
    <dict><key>path</key><string>/Applications/Other.app</string></dict>
  </array>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata
            .get("system.firewallConfigType")
            .map(String::as_str),
        Some("macos-alf")
    );
    assert_eq!(
        metadata
            .get("system.firewallGlobalState")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata
            .get("system.firewallStealthEnabled")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata
            .get("system.firewallAllowSignedEnabled")
            .map(String::as_str),
        Some("false")
    );
    assert_eq!(
        metadata
            .get("system.firewallApplicationRuleCount")
            .map(String::as_str),
        Some("2")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_global_preferences() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Preferences/.GlobalPreferences.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>AppleLocale</key><string>en_US</string>
  <key>AppleCountry</key><string>US</string>
  <key>AppleLanguages</key>
  <array>
    <string>en-US</string>
    <string>es-US</string>
  </array>
  <key>AppleMeasurementUnits</key><string>Inches</string>
  <key>AppleTemperatureUnit</key><string>Fahrenheit</string>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.locale").map(String::as_str),
        Some("en_US")
    );
    assert_eq!(
        metadata.get("system.languages").map(String::as_str),
        Some("en-US, es-US")
    );
    assert_eq!(
        metadata.get("system.temperatureUnit").map(String::as_str),
        Some("Fahrenheit")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_install_history() {
    let metadata = system_identity_metadata_from_bytes(
            "/Library/Receipts/InstallHistory.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<array>
  <dict>
    <key>date</key><date>2024-01-01T00:00:00Z</date>
    <key>displayName</key><string>macOS Security Response</string>
    <key>displayVersion</key><string>1.0</string>
  </dict>
  <dict>
    <key>date</key><date>2026-06-01T12:34:56Z</date>
    <key>displayName</key><string>macOS Update</string>
    <key>displayVersion</key><string>15.5</string>
    <key>packageIdentifiers</key>
    <array>
      <string>com.apple.pkg.update.os</string>
      <string>com.apple.pkg.update.firmware</string>
    </array>
  </dict>
</array>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata
            .get("system.installHistoryCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.latestInstallName").map(String::as_str),
        Some("macOS Update")
    );
    assert_eq!(
        metadata
            .get("system.latestInstallVersion")
            .map(String::as_str),
        Some("15.5")
    );
    assert_eq!(
        metadata
            .get("system.latestInstallPackages")
            .map(String::as_str),
        Some("com.apple.pkg.update.os, com.apple.pkg.update.firmware")
    );
    assert_eq!(
        metadata.get("system.latestInstallDate").map(String::as_str),
        Some("2026-06-01T12:34:56Z")
    );
}

#[test]
fn system_identity_metadata_extracts_macos_disk_management() {
    let metadata = system_identity_metadata_from_bytes(
            "/var/db/DiskManagement.plist",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>AllDisksAndPartitions</key>
  <array>
    <dict>
      <key>VolumeName</key><string>Macintosh HD</string>
      <key>VolumeUUID</key><string>11111111-2222-3333-4444-555555555555</string>
      <key>BSD Name</key><string>disk3s1</string>
      <key>DAVolumeKind</key><string>apfs</string>
      <key>DAVolumePath</key><string>/</string>
      <key>DAMediaSize</key><integer>512000000000</integer>
    </dict>
    <dict>
      <key>DAVolumeName</key><string>Case Data</string>
      <key>DAVolumeUUID</key><string>aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee</string>
      <key>DAMediaBSDName</key><string>disk4s2</string>
      <key>DAMediaContent</key><string>Apple_HFS</string>
      <key>MountPoint</key><string>/Volumes/Case Data</string>
      <key>Size</key><integer>1024</integer>
    </dict>
  </array>
</dict>
</plist>
"#,
        );

    assert_eq!(
        metadata.get("system.identityStatus").map(String::as_str),
        Some("parsed")
    );
    assert_eq!(
        metadata.get("system.volumeCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.volumeNames").map(String::as_str),
        Some("Macintosh HD; Case Data")
    );
    assert_eq!(
        metadata.get("system.diskIdentifiers").map(String::as_str),
        Some("disk3s1; disk4s2")
    );
    assert_eq!(
        metadata.get("system.volumeFilesystems").map(String::as_str),
        Some("apfs; Apple_HFS")
    );
    assert_eq!(
        metadata.get("system.volumeMounts").map(String::as_str),
        Some("/; /Volumes/Case Data")
    );
    assert_eq!(
        metadata.get("system.totalVolumeBytes").map(String::as_str),
        Some("512000001024")
    );
    let volumes = metadata
        .get("system.volumes")
        .expect("volume descriptions should be captured");
    assert!(volumes.contains("Macintosh HD (disk3s1, apfs, mounted=/"));
    assert!(volumes.contains("Case Data (disk4s2, Apple_HFS, mounted=/Volumes/Case Data"));
}

#[test]
fn system_identity_source_classifier_matches_known_identity_files() {
    assert!(is_system_identity_source("/Windows/System32/config/SYSTEM"));
    assert!(is_system_identity_source(
        "/Windows/System32/config/SOFTWARE"
    ));
    assert!(is_system_identity_source("/Windows/System32/config/SAM"));
    assert!(is_system_identity_source(
        "/Windows/System32/config/SECURITY"
    ));
    assert!(is_system_identity_source("/etc/machine-id"));
    assert!(is_system_identity_source("/var/lib/dbus/machine-id"));
    assert!(is_system_identity_source("/etc/machine-info"));
    assert!(is_system_identity_source("/proc/cpuinfo"));
    assert!(is_system_identity_source("/proc/meminfo"));
    assert!(is_system_identity_source("/etc/default/locale"));
    assert!(is_system_identity_source("/etc/timezone"));
    assert!(is_system_identity_source("/etc/localtime"));
    assert!(is_system_identity_source("/private/etc/localtime"));
    assert!(is_system_identity_source("/var/db/timezone/localtime"));
    assert!(is_system_identity_source("/etc/fstab"));
    assert!(is_system_identity_source("/etc/mtab"));
    assert!(is_system_identity_source("/etc/network/interfaces"));
    assert!(is_system_identity_source("/etc/resolv.conf"));
    assert!(is_system_identity_source("/private/etc/resolv.conf"));
    assert!(is_system_identity_source("/etc/hosts"));
    assert!(is_system_identity_source("/private/etc/hosts"));
    assert!(is_system_identity_source("/etc/passwd"));
    assert!(is_system_identity_source("/etc/group"));
    assert!(is_system_identity_source("/etc/shadow"));
    assert!(is_system_identity_source("/etc/gshadow"));
    assert!(is_system_identity_source(
        "/private/var/db/dslocal/nodes/Default/users/alice.plist"
    ));
    assert!(is_system_identity_source(
        "/private/var/db/dslocal/nodes/Default/groups/admin.plist"
    ));
    assert!(is_system_identity_source(
        "/etc/NetworkManager/system-connections/Corp WiFi.nmconnection"
    ));
    assert!(is_system_identity_source(
        "/var/lib/NetworkManager/system-connections/Corp WiFi.nmconnection"
    ));
    assert!(is_system_identity_source(
        "/etc/sysconfig/network-scripts/ifcfg-ens192"
    ));
    assert!(is_system_identity_source(
        "/etc/systemd/network/20-wired.network"
    ));
    assert!(is_system_identity_source("/etc/netplan/01-netcfg.yaml"));
    assert!(is_system_identity_source(
        "/ProgramData/Microsoft/Wlansvc/Profiles/Interfaces/{iface}/{profile}.xml"
    ));
    assert!(is_system_identity_source("/home/alice/.bash_history"));
    assert!(is_system_identity_source("/Users/alice/.zsh_history"));
    assert!(is_system_identity_source(
            "/Users/Alice/AppData/Roaming/Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt"
        ));
    assert!(is_system_identity_source("/sys/class/dmi/id/product_uuid"));
    assert!(is_system_identity_source(
        "/sys/class/dmi/id/product_version"
    ));
    assert!(is_system_identity_source(
        "/sys/devices/virtual/dmi/id/product_sku"
    ));
    assert!(is_system_identity_source(
        "/sys/devices/virtual/dmi/id/board_asset_tag"
    ));
    assert!(is_system_identity_source("/sys/class/dmi/id/board_vendor"));
    assert!(is_system_identity_source(
        "/sys/devices/virtual/dmi/id/chassis_asset_tag"
    ));
    assert!(is_system_identity_source(
        "/sys/class/dmi/id/chassis_serial"
    ));
    assert!(is_system_identity_source("/sys/class/dmi/id/bios_date"));
    assert!(is_system_identity_source("/sys/class/dmi/id/bios_release"));
    assert!(is_system_identity_source(
        "/System/Library/CoreServices/SystemVersion.plist"
    ));
    assert!(is_system_identity_source("/var/db/DiskManagement.plist"));
    assert!(is_system_identity_source(
        "/case/SystemProfiler/SPHardwareDataType.plist"
    ));
    assert!(is_system_identity_source(
        "/case/IORegistry/IOPlatformExpertDevice.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Preferences/SystemConfiguration/preferences.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Preferences/SystemConfiguration/NetworkInterfaces.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Preferences/SystemConfiguration/com.apple.airport.preferences.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Preferences/com.apple.wifi.known-networks.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Preferences/com.apple.alf.plist"
    ));
    assert!(is_system_identity_source("/etc/sysconfig/iptables"));
    assert!(is_system_identity_source("/etc/iptables/rules.v4"));
    assert!(is_system_identity_source(
        "/Windows/System32/LogFiles/Firewall/pfirewall.log"
    ));
    assert!(is_system_identity_source("/Windows/Panther/setupact.log"));
    assert!(is_system_identity_source("/Windows/Panther/setuperr.log"));
    assert!(is_system_identity_source("/Windows/INF/setupapi.dev.log"));
    assert!(is_system_identity_source(
        "/Library/Preferences/.GlobalPreferences.plist"
    ));
    assert!(is_system_identity_source(
        "/Library/Receipts/InstallHistory.plist"
    ));
    assert!(!is_system_identity_source(
        "/Users/test/Documents/notes.txt"
    ));
    assert!(!is_system_identity_source(
        "/Users/test/Library/Preferences/preferences.plist"
    ));
}

#[test]
fn source_input_identity_path_prefers_entry_path_for_image_sources() {
    let source = HashSourceInput {
        path: Some("/cases/disk.E01".to_string()),
        container_path: Some("/cases/disk.E01".to_string()),
        entry_path: Some(r"\Windows\System32\config\SYSTEM".to_string()),
        nested_archive_path: None,
        container_type: Some("e01".to_string()),
        size: Some(1024),
        data_addr: None,
        item_addr: None,
    };

    assert_eq!(
        source_input_identity_path(&source),
        "/Windows/System32/config/SYSTEM"
    );
    assert!(is_system_identity_source(&source_input_identity_path(
        &source
    )));
}

#[test]
fn source_input_identity_path_uses_local_file_path_when_no_entry() {
    let source = HashSourceInput {
        path: Some(r"C:\Evidence\etc\machine-id".to_string()),
        container_path: None,
        entry_path: None,
        nested_archive_path: None,
        container_type: Some("disk".to_string()),
        size: Some(32),
        data_addr: None,
        item_addr: None,
    };

    assert_eq!(
        source_input_identity_path(&source),
        "C:/Evidence/etc/machine-id"
    );
    assert!(is_system_identity_source(&source_input_identity_path(
        &source
    )));
}

#[test]
fn registry_identity_source_classifier_matches_windows_hives() {
    assert!(is_windows_registry_identity_source(
        "ad1:/Windows/System32/config/SYSTEM"
    ));
    assert!(is_windows_registry_identity_source(
        "e01:/Windows/System32/config/SOFTWARE"
    ));
    assert!(is_windows_registry_identity_source(
        "ad1:/Windows/System32/config/SAM"
    ));
    assert!(is_windows_registry_identity_source(
        "ad1:/Windows/System32/config/SECURITY"
    ));
    assert!(!is_windows_registry_identity_source(
        "ad1:/Users/test/NTUSER.DAT"
    ));
}

#[test]
fn windows_sam_account_metadata_summarizes_names_without_hash_values() {
    let metadata = registry_sam_account_metadata_from_names(
        vec![
            "Administrator".to_string(),
            "Guest".to_string(),
            "Alice".to_string(),
        ],
        vec![
            "Administrators".to_string(),
            "Remote Desktop Users".to_string(),
        ],
    );

    assert_eq!(
        metadata.get("system.accountConfigType").map(String::as_str),
        Some("windows-sam")
    );
    assert_eq!(
        metadata.get("system.localUserCount").map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata.get("system.localUsers").map(String::as_str),
        Some("Administrator; Guest; Alice")
    );
    assert_eq!(
        metadata
            .get("system.administratorAccountPresent")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata
            .get("system.guestAccountPresent")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata.get("system.localGroupCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.adminGroups").map(String::as_str),
        Some("Administrators")
    );
    assert!(!metadata
        .keys()
        .any(|key| key.to_ascii_lowercase().contains("hash")));
}

#[test]
fn windows_security_metadata_summarizes_without_secret_values() {
    let metadata = registry_security_metadata_from_names(
        vec![
            "S-1-5-18".to_string(),
            "S-1-5-19".to_string(),
            "S-1-5-20".to_string(),
        ],
        vec!["NL$KM".to_string(), "DefaultPassword".to_string()],
    );

    assert_eq!(
        metadata
            .get("system.securityHivePresent")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        metadata
            .get("system.securityAccountSidCount")
            .map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata
            .get("system.securityAccountSids")
            .map(String::as_str),
        Some("S-1-5-18; S-1-5-19; S-1-5-20")
    );
    assert_eq!(
        metadata.get("system.lsaSecretCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.lsaSecretsPresent").map(String::as_str),
        Some("true")
    );
    assert!(!metadata.values().any(|value| value.contains("NL$KM")));
    assert!(!metadata
        .values()
        .any(|value| value.contains("DefaultPassword")));
}

#[test]
fn windows_profile_list_metadata_summarizes_profile_sids_paths_and_names() {
    let mut values = WindowsProfileListMetadata::default();
    collect_windows_profile_list_metadata(
        &mut values,
        "S-1-5-21-111-222-333-1001",
        Some(r"C:\Users\Alice".to_string()),
    );
    collect_windows_profile_list_metadata(
        &mut values,
        "S-1-5-21-111-222-333-1002",
        Some("C:/Users/Bob".to_string()),
    );
    collect_windows_profile_list_metadata(&mut values, "S-1-5-18", None);

    let metadata = windows_profile_list_metadata_to_map(values);

    assert_eq!(
        metadata.get("system.profileCount").map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata.get("system.profileSids").map(String::as_str),
        Some("S-1-5-21-111-222-333-1001; S-1-5-21-111-222-333-1002; S-1-5-18")
    );
    assert_eq!(
        metadata.get("system.profileNames").map(String::as_str),
        Some("Alice; Bob")
    );
    assert_eq!(
        metadata.get("system.profilePaths").map(String::as_str),
        Some(r"C:\Users\Alice; C:/Users/Bob")
    );
    let profiles = metadata
        .get("system.profiles")
        .expect("profile descriptions should be captured");
    assert!(profiles.contains(r"Alice (S-1-5-21-111-222-333-1001, C:\Users\Alice)"));
    assert!(profiles.contains("Bob (S-1-5-21-111-222-333-1002, C:/Users/Bob)"));
    assert!(profiles.contains("S-1-5-18"));
}

#[test]
fn windows_profile_name_from_path_handles_windows_and_normalized_paths() {
    assert_eq!(
        windows_profile_name_from_path(r"C:\Users\Alice").as_deref(),
        Some("Alice")
    );
    assert_eq!(
        windows_profile_name_from_path("/Users/Bob/").as_deref(),
        Some("Bob")
    );
    assert_eq!(windows_profile_name_from_path("").as_deref(), None);
}

#[test]
fn windows_network_list_metadata_summarizes_profiles_and_categories() {
    let mut values = WindowsNetworkListMetadata::default();
    collect_windows_network_list_metadata(
        &mut values,
        Some("Corp WiFi".to_string()),
        Some("Managed network".to_string()),
        Some("domain-authenticated".to_string()),
    );
    collect_windows_network_list_metadata(
        &mut values,
        Some("Guest".to_string()),
        None,
        Some("public".to_string()),
    );
    collect_windows_network_list_metadata(
        &mut values,
        None,
        Some("Ethernet 2".to_string()),
        Some("private".to_string()),
    );

    let metadata = windows_network_list_metadata_to_map(values);

    assert_eq!(
        metadata
            .get("system.networkProfileCount")
            .map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata
            .get("system.networkProfileNames")
            .map(String::as_str),
        Some("Corp WiFi; Guest")
    );
    assert_eq!(
        metadata
            .get("system.networkProfileCategories")
            .map(String::as_str),
        Some("domain-authenticated; public; private")
    );
    assert_eq!(
        metadata.get("system.networkProfiles").map(String::as_str),
        Some("Corp WiFi (domain-authenticated); Guest (public); Ethernet 2 (private)")
    );
}

#[test]
fn windows_network_category_name_maps_registry_values() {
    assert_eq!(
        windows_network_category_name(CellValue::U32(0)).as_deref(),
        Some("public")
    );
    assert_eq!(
        windows_network_category_name(CellValue::I32(1)).as_deref(),
        Some("private")
    );
    assert_eq!(
        windows_network_category_name(CellValue::U32(2)).as_deref(),
        Some("domain-authenticated")
    );
    assert_eq!(
        windows_network_category_name(CellValue::U32(9)).as_deref(),
        Some("category-9")
    );
}

#[test]
fn windows_driver_service_metadata_summarizes_driver_services() {
    let mut values = WindowsDriverServiceMetadata::default();
    collect_windows_driver_service_metadata(
        &mut values,
        "storflt",
        Some("Contoso Storage Filter".to_string()),
        Some(r"\SystemRoot\System32\drivers\storflt.sys".to_string()),
        Some("FSFilter Activity Monitor".to_string()),
        Some("boot".to_string()),
        Some("file-system-driver".to_string()),
    );
    collect_windows_driver_service_metadata(
        &mut values,
        "ndiswan",
        None,
        Some(r"System32\Drivers\ndiswan.sys".to_string()),
        Some("NDIS".to_string()),
        Some("system".to_string()),
        Some("kernel-driver".to_string()),
    );

    let metadata = windows_driver_service_metadata_to_map(values);

    assert_eq!(
        metadata
            .get("system.driverServiceCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.driverServices").map(String::as_str),
        Some("storflt; ndiswan")
    );
    assert_eq!(
        metadata.get("system.driverImagePaths").map(String::as_str),
        Some(r"\SystemRoot\System32\drivers\storflt.sys; System32\Drivers\ndiswan.sys")
    );
    assert_eq!(
        metadata.get("system.driverGroups").map(String::as_str),
        Some("FSFilter Activity Monitor; NDIS")
    );
    assert_eq!(
        metadata.get("system.driverStartTypes").map(String::as_str),
        Some("boot; system")
    );
    assert_eq!(
        metadata
            .get("system.driverServiceDetails")
            .map(String::as_str),
        Some(
            r"Contoso Storage Filter (file-system-driver; start=boot; group=FSFilter Activity Monitor; image=\SystemRoot\System32\drivers\storflt.sys); ndiswan (kernel-driver; start=system; group=NDIS; image=System32\Drivers\ndiswan.sys)"
        )
    );
}

#[test]
fn windows_driver_service_helpers_map_registry_values_and_paths() {
    assert_eq!(
        windows_driver_service_type_name(CellValue::U32(1)).as_deref(),
        Some("kernel-driver")
    );
    assert_eq!(
        windows_driver_service_type_name(CellValue::I32(2)).as_deref(),
        Some("file-system-driver")
    );
    assert_eq!(
        windows_driver_service_type_name(CellValue::U32(16)).as_deref(),
        None
    );
    assert_eq!(
        windows_service_start_name(CellValue::String("0x2".to_string())).as_deref(),
        Some("auto")
    );
    assert_eq!(
        windows_service_start_name(CellValue::U32(4)).as_deref(),
        Some("disabled")
    );
    assert!(is_windows_driver_image_path(
        r"\SystemRoot\System32\drivers\kbdclass.sys"
    ));
    assert!(!is_windows_driver_image_path(
        r"\SystemRoot\System32\svchost.exe"
    ));
}

#[test]
fn windows_mounted_devices_metadata_summarizes_drive_letters_and_volume_guids() {
    let mut values = WindowsMountedDevicesMetadata::default();
    collect_windows_mounted_device_name(&mut values, r"\DosDevices\c:");
    collect_windows_mounted_device_name(
        &mut values,
        r"\??\Volume{12345678-1234-1234-1234-123456789abc}",
    );
    collect_windows_mounted_device_name(&mut values, r"\Device\HarddiskVolumeShadowCopy1");

    let metadata = windows_mounted_devices_metadata_to_map(values);

    assert_eq!(
        metadata
            .get("system.mountedDeviceCount")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("system.driveLetters").map(String::as_str),
        Some("C:")
    );
    assert_eq!(
        metadata.get("system.volumeGuids").map(String::as_str),
        Some("Volume{12345678-1234-1234-1234-123456789abc}")
    );
    assert_eq!(
        metadata.get("system.mountedDevices").map(String::as_str),
        Some("drive C:; Volume{12345678-1234-1234-1234-123456789abc}")
    );
}

#[test]
fn windows_mounted_device_helpers_validate_drive_and_volume_names() {
    assert!(is_windows_drive_letter("C:"));
    assert!(is_windows_drive_letter("z:"));
    assert!(!is_windows_drive_letter("CD:"));
    assert!(!is_windows_drive_letter("1:"));
    assert_eq!(
        extract_windows_volume_guid_name(r"\??\Volume{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}\")
            .as_deref(),
        Some("Volume{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}")
    );
    assert_eq!(
        extract_windows_volume_guid_name(r"\Device\Harddisk0").as_deref(),
        None
    );
}

#[test]
fn windows_registry_identity_mappings_cover_os_provenance_values() {
    assert!(WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES
        .iter()
        .any(|mapping| mapping.value_name == "UBR"
            && mapping.metadata_key == "system.osUpdateBuildRevision"));
    assert!(WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES
        .iter()
        .any(|mapping| mapping.value_name == "BuildLabEx"
            && mapping.metadata_key == "system.osBuildLabExtended"));
    assert!(WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES
        .iter()
        .any(|mapping| mapping.value_name == "InstallDate"
            && mapping.metadata_key == "system.osInstallDateEpoch"));
    assert!(WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES
        .iter()
        .any(|mapping| mapping.value_name == "SystemRoot"
            && mapping.metadata_key == "system.systemRoot"));
}

#[test]
fn registry_value_text_converts_scalar_identity_values() {
    assert_eq!(
        registry_value_text(CellValue::String("Windows 11 Pro".to_string())).as_deref(),
        Some("Windows 11 Pro")
    );
    assert_eq!(
        registry_value_text(CellValue::MultiString(vec![
            "example".to_string(),
            "local".to_string()
        ]))
        .as_deref(),
        Some("example; local")
    );
    assert_eq!(
        registry_value_text(CellValue::U32(22631)).as_deref(),
        Some("22631")
    );
    assert_eq!(
        registry_value_text(CellValue::U64(1_713_312_000)).as_deref(),
        Some("1713312000")
    );
    assert_eq!(
        registry_value_texts(CellValue::MultiString(vec![
            "192.0.2.10".to_string(),
            "192.0.2.11".to_string()
        ])),
        vec!["192.0.2.10".to_string(), "192.0.2.11".to_string()]
    );
    assert!(registry_value_text(CellValue::Binary(vec![1, 2, 3])).is_none());
}

#[test]
fn windows_tcpip_interface_metadata_flattens_network_values() {
    let mut values = WindowsTcpipInterfaceMetadata::default();
    push_unique_limited(
        &mut values.interfaces,
        "{12345678-1234-1234-1234-123456789abc}".to_string(),
    );
    for value in split_windows_registry_network_list("192.0.2.10 0.0.0.0,192.0.2.11") {
        if is_useful_windows_network_value(&value) {
            push_unique_limited(&mut values.addresses, value);
        }
    }
    for value in split_windows_registry_network_list("192.0.2.1; 255.255.255.255") {
        if is_useful_windows_network_value(&value) {
            push_unique_limited(&mut values.gateways, value);
        }
    }
    for value in split_windows_registry_network_list("1.1.1.1 8.8.8.8") {
        if is_useful_windows_network_value(&value) {
            push_unique_limited(&mut values.dns_servers, value);
        }
    }
    push_unique_limited(&mut values.domains, "corp.example".to_string());
    push_unique_limited(&mut values.dhcp_servers, "192.0.2.254".to_string());
    push_unique_limited(
            &mut values.descriptions,
            "{12345678-1234-1234-1234-123456789abc} (ip=192.0.2.10,192.0.2.11; gateway=192.0.2.1; dns=1.1.1.1,8.8.8.8)".to_string(),
        );

    let metadata = windows_tcpip_interface_metadata_to_map(values);

    assert_eq!(
        metadata.get("system.networkInterfaces").map(String::as_str),
        Some("{12345678-1234-1234-1234-123456789abc}")
    );
    assert_eq!(
        metadata.get("system.ipv4Addresses").map(String::as_str),
        Some("192.0.2.10; 192.0.2.11")
    );
    assert_eq!(
        metadata.get("system.gateways").map(String::as_str),
        Some("192.0.2.1")
    );
    assert_eq!(
        metadata.get("system.dnsServers").map(String::as_str),
        Some("1.1.1.1; 8.8.8.8")
    );
    assert_eq!(
        metadata.get("system.networkDomains").map(String::as_str),
        Some("corp.example")
    );
    assert_eq!(
        metadata.get("system.dhcpServers").map(String::as_str),
        Some("192.0.2.254")
    );
}

#[test]
fn windows_registry_identity_mappings_cover_hardware_and_oem_values() {
    let system_values: BTreeMap<&str, &str> = WINDOWS_SYSTEM_INFORMATION_REGISTRY_VALUES
        .iter()
        .map(|mapping| (mapping.value_name, mapping.metadata_key))
        .collect();
    assert_eq!(
        system_values.get("SystemManufacturer").copied(),
        Some("system.manufacturer")
    );
    assert_eq!(
        system_values.get("SystemProductName").copied(),
        Some("system.model")
    );
    assert_eq!(
        system_values.get("SystemSerialNumber").copied(),
        Some("system.serialNumber")
    );
    assert_eq!(
        system_values.get("ComputerHardwareIds").copied(),
        Some("system.hardwareIds")
    );

    let oem_values: BTreeMap<&str, &str> = WINDOWS_SOFTWARE_OEM_INFORMATION_REGISTRY_VALUES
        .iter()
        .map(|mapping| (mapping.value_name, mapping.metadata_key))
        .collect();
    assert_eq!(
        oem_values.get("Manufacturer").copied(),
        Some("system.oemManufacturer")
    );
    assert_eq!(oem_values.get("Model").copied(), Some("system.oemModel"));

    let current_version_values: BTreeMap<&str, &str> =
        WINDOWS_SOFTWARE_CURRENT_VERSION_REGISTRY_VALUES
            .iter()
            .map(|mapping| (mapping.value_name, mapping.metadata_key))
            .collect();
    assert_eq!(
        current_version_values.get("ProductName").copied(),
        Some("system.osName")
    );
    assert_eq!(
        current_version_values.get("CurrentBuildNumber").copied(),
        Some("system.osBuildNumber")
    );
}

#[test]
fn normalized_to_db_artifact_rejects_oversized_artifact_size() {
    let artifact = NormalizedArtifact {
        id: "huge-artifact".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "/case/huge.bin".to_string(),
        },
        source_id: "/case/huge.bin".to_string(),
        name: "huge.bin".to_string(),
        extension: Some("bin".to_string()),
        size: u64::MAX,
        mime_type: Some("application/octet-stream".to_string()),
        type_description: "Binary Data".to_string(),
        category: "binary".to_string(),
        confidence: "medium".to_string(),
        is_text: false,
        content_preview: None,
        metadata: BTreeMap::new(),
    };

    let err = normalized_to_db_artifact(&artifact, None, "test-extractor".to_string())
        .expect_err("artifact conversion should reject unrepresentable size");

    assert!(err.contains("Artifact size exceeds project DB range"));
}

#[test]
fn normalized_to_db_artifact_normalizes_extractor_label() {
    let artifact = NormalizedArtifact {
        id: "artifact-1".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "/case/a.txt".to_string(),
        },
        source_id: "/case/a.txt".to_string(),
        name: "a.txt".to_string(),
        extension: Some("txt".to_string()),
        size: 42,
        mime_type: Some("text/plain".to_string()),
        type_description: "Plain Text".to_string(),
        category: "text".to_string(),
        confidence: "high".to_string(),
        is_text: true,
        content_preview: Some("hello".to_string()),
        metadata: BTreeMap::new(),
    };
    let oversized = format!("  {}é  ", "x".repeat(MAX_ARTIFACT_EXTRACTOR_CHARS + 64));

    let record = normalized_to_db_artifact(&artifact, None, oversized)
        .expect("artifact conversion should succeed");
    assert_eq!(
        record.extractor.chars().count(),
        MAX_ARTIFACT_EXTRACTOR_CHARS
    );
    assert!(record.extractor.starts_with('x'));

    let defaulted = normalized_to_db_artifact(&artifact, None, "   ".to_string())
        .expect("artifact conversion should succeed");
    assert_eq!(defaulted.extractor, DEFAULT_ARTIFACT_EXTRACTOR);
}

#[test]
fn normalized_to_db_artifact_bounds_preview_and_metadata() {
    let mut metadata = BTreeMap::new();
    for index in 0..(MAX_ARTIFACT_METADATA_ENTRIES + 25) {
        metadata.insert(
            format!("key-{index}"),
            "é".repeat(MAX_ARTIFACT_FIELD_CHARS + 32),
        );
    }
    let artifact = NormalizedArtifact {
        id: "artifact-1".to_string(),
        source_ref: EvidenceSourceRef::LocalFile {
            path: "/case/a.txt".to_string(),
        },
        source_id: "/case/a.txt".to_string(),
        name: "a.txt".to_string(),
        extension: Some("txt".to_string()),
        size: 42,
        mime_type: Some("text/plain".to_string()),
        type_description: "Plain Text".to_string(),
        category: "text".to_string(),
        confidence: "high".to_string(),
        is_text: true,
        content_preview: Some("p".repeat(MAX_ARTIFACT_PREVIEW_CHARS + 32)),
        metadata,
    };

    let record = normalized_to_db_artifact(&artifact, None, "test-extractor".to_string())
        .expect("artifact conversion should succeed");

    let preview = record.content_preview.as_deref().unwrap();
    assert_eq!(preview.chars().count(), MAX_ARTIFACT_PREVIEW_CHARS);
    assert!(preview.ends_with(ARTIFACT_TRUNCATED_SUFFIX));

    let metadata: BTreeMap<String, String> =
        serde_json::from_str(record.metadata_json.as_deref().unwrap()).unwrap();
    assert_eq!(metadata.len(), MAX_ARTIFACT_METADATA_ENTRIES);
    assert!(metadata
        .values()
        .all(|value| value.chars().count() == MAX_ARTIFACT_METADATA_VALUE_CHARS));
    assert!(metadata
        .values()
        .all(|value| value.ends_with(ARTIFACT_TRUNCATED_SUFFIX)));
}

#[test]
fn bounded_artifact_record_for_response_caps_payloads_and_preserves_json() {
    let artifact = DbNormalizedArtifact {
        id: "artifact-1".to_string(),
        evidence_file_id: Some("ev-1".to_string()),
        source_id: "s".repeat(MAX_ARTIFACT_FIELD_CHARS + 32),
        source_ref_json: serde_json::json!({
            "kind": "localFile",
            "path": "x".repeat(MAX_ARTIFACT_JSON_CHARS + 32)
        })
        .to_string(),
        name: "n".repeat(MAX_ARTIFACT_FIELD_CHARS + 32),
        extension: Some("txt".to_string()),
        size: 42,
        mime_type: Some("text/plain".to_string()),
        type_description: "Plain Text".to_string(),
        category: "text".to_string(),
        confidence: "high".to_string(),
        is_text: true,
        content_preview: Some("p".repeat(MAX_ARTIFACT_PREVIEW_CHARS + 32)),
        metadata_json: Some(
            serde_json::json!({
                "large": "m".repeat(MAX_ARTIFACT_JSON_CHARS + 32)
            })
            .to_string(),
        ),
        extracted_at: "2026-02-16T10:00:00Z".to_string(),
        extractor: "test-extractor".to_string(),
    };

    let bounded = bounded_artifact_record_for_response(artifact);

    assert_eq!(bounded.source_id.chars().count(), MAX_ARTIFACT_FIELD_CHARS);
    assert!(bounded.source_id.ends_with(ARTIFACT_TRUNCATED_SUFFIX));
    assert_eq!(bounded.name.chars().count(), MAX_ARTIFACT_FIELD_CHARS);
    assert_eq!(
        bounded.content_preview.as_deref().unwrap().chars().count(),
        MAX_ARTIFACT_PREVIEW_CHARS
    );
    assert!(serde_json::from_str::<serde_json::Value>(&bounded.source_ref_json).is_ok());
    assert!(
        serde_json::from_str::<serde_json::Value>(bounded.metadata_json.as_deref().unwrap())
            .is_ok()
    );
}

#[test]
fn bounded_artifact_json_value_caps_arrays_and_depth() {
    let json = serde_json::json!({
        "items": (0..(MAX_ARTIFACT_JSON_ITEMS + 10)).collect::<Vec<_>>(),
        "nested": {"a": {"b": {"c": {"d": "too deep"}}}}
    })
    .to_string();

    let bounded = bounded_artifact_json_text(&json, MAX_ARTIFACT_JSON_CHARS);
    let value: serde_json::Value = serde_json::from_str(&bounded).unwrap();

    assert_eq!(
        value["items"].as_array().unwrap().len(),
        MAX_ARTIFACT_JSON_ITEMS
    );
    assert!(bounded.contains(ARTIFACT_TRUNCATED_SUFFIX));
}

#[test]
fn copy_sqlite_artifact_source_accepts_chunked_reads() {
    let source = TestByteSource::new(10, b"0123456789", 3);
    let mut output = Vec::new();

    super::source_cache::copy_artifact_source(
        &source,
        source.len().unwrap(),
        "test-source.sqlite",
        &mut output,
        "SQLite artifact",
    )
    .unwrap();

    assert_eq!(output, b"0123456789");
}

#[test]
fn copy_sqlite_artifact_source_rejects_short_reads() {
    let source = TestByteSource::new(8, b"abc", 8);
    let mut output = Vec::new();

    let err = super::source_cache::copy_artifact_source(
        &source,
        source.len().unwrap(),
        "test-source.sqlite",
        &mut output,
        "SQLite artifact",
    )
    .unwrap_err();

    assert!(err.contains("Short read materializing SQLite artifact source"));
    assert!(err.contains("expected 8 bytes but read 3 bytes"));
    assert_eq!(output, b"abc");
}

#[test]
fn checked_sqlite_copy_offset_add_rejects_overflow() {
    let err = checked_sqlite_copy_offset_add(u64::MAX, 1, "test-source.sqlite").unwrap_err();

    assert!(err.contains("SQLite artifact copy offset overflow"));
    assert!(err.contains("test-source.sqlite"));
}

#[test]
fn sqlite_artifact_rechecks_same_size_replacement() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let conn = Connection::open(tmp.path()).unwrap();
    conn.execute_batch("CREATE TABLE data(id); INSERT INTO data VALUES(1);")
        .unwrap();
    let source: HashSourceInput =
        serde_json::from_value(serde_json::json!({"path":tmp.path()})).unwrap();
    let before = sqlite_artifact_metadata_from_source(&source).unwrap();
    let size = std::fs::metadata(tmp.path()).unwrap().len();
    conn.execute_batch("INSERT INTO data VALUES(2);").unwrap();
    assert_eq!(size, std::fs::metadata(tmp.path()).unwrap().len());
    let after = sqlite_artifact_metadata_from_source(&source).unwrap();
    assert_ne!(before["sqlite.sourceSha256"], after["sqlite.sourceSha256"]);
    assert_eq!(after["sqlite.totalRows"], "2");
}

#[test]
fn registry_identity_rechecks_same_size_vfs_source_and_removes_private_copies() {
    let reference = EvidenceSourceRef::VfsEntry {
        container_path: "/cases/windows.ad1".to_string(),
        entry_path: "/Windows/System32/config/SYSTEM".to_string(),
        container_type: Some("ad1".to_string()),
    };
    let id = reference.display_id();
    let first = TestByteSource::with_source_ref(reference.clone(), 8, b"old-hive", 2);
    let second = TestByteSource::with_source_ref(reference, 8, b"new-hive", 2);
    let a = stage_registry_identity_source(&first, 8, &id).unwrap();
    let b = stage_registry_identity_source(&second, 8, &id).unwrap();
    assert_ne!(a.path(), b.path());
    assert_eq!(std::fs::read(a.path()).unwrap(), b"old-hive");
    assert_eq!(std::fs::read(b.path()).unwrap(), b"new-hive");
    let path = a.path().to_path_buf();
    drop(a);
    assert!(!path.exists());
    assert!(stage_registry_identity_source(&second, 7, &id).is_err());
}

#[test]
fn sqlite_artifact_metadata_from_source_extracts_schema_summary() {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let conn = Connection::open(tmp.path()).unwrap();
    conn.execute_batch(
        "CREATE TABLE contacts (id INTEGER PRIMARY KEY, name TEXT, email TEXT);
             CREATE TABLE logs (id INTEGER PRIMARY KEY, level TEXT, message TEXT);
             INSERT INTO contacts VALUES (1, 'Alice', 'alice@example.com');
             INSERT INTO contacts VALUES (2, 'Bob', 'bob@example.com');
             INSERT INTO logs VALUES (1, 'info', 'started');
             CREATE VIEW contact_names AS SELECT name FROM contacts;",
    )
    .unwrap();
    drop(conn);

    let source = HashSourceInput {
        path: Some(tmp.path().to_string_lossy().to_string()),
        container_path: None,
        entry_path: None,
        nested_archive_path: None,
        container_type: Some("disk".to_string()),
        size: Some(std::fs::metadata(tmp.path()).unwrap().len()),
        data_addr: None,
        item_addr: None,
    };

    let metadata = sqlite_artifact_metadata_from_source(&source).unwrap();

    assert_eq!(
        metadata.get("sqlite.tableCount").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        metadata.get("sqlite.viewCount").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        metadata.get("sqlite.totalRows").map(String::as_str),
        Some("3")
    );
    assert_eq!(
        metadata.get("sqlite.tableNames").map(String::as_str),
        Some("contacts, logs")
    );
    assert!(metadata
        .get("sqlite.tables")
        .is_some_and(|value| value.contains("contacts (2 rows, 3 cols)")));
    assert_eq!(
        metadata.get("sqlite.largestTable").map(String::as_str),
        Some("contacts (2 rows)")
    );
}

#[test]
fn sqlite_total_rows_clamps_negative_counts_and_saturates() {
    let tables = vec![
        crate::viewer::document::database_viewer::TableSummary {
            name: "negative".to_string(),
            row_count: -25,
            column_count: 1,
            is_system: false,
        },
        crate::viewer::document::database_viewer::TableSummary {
            name: "huge".to_string(),
            row_count: i64::MAX,
            column_count: 1,
            is_system: false,
        },
        crate::viewer::document::database_viewer::TableSummary {
            name: "extra".to_string(),
            row_count: 42,
            column_count: 1,
            is_system: false,
        },
    ];

    assert_eq!(sqlite_total_rows(&tables), i64::MAX);
}

#[test]
fn platform_identity_round_trips_through_extraction_and_batch_storage() {
    let dir = tempfile::tempdir().unwrap();
    let db = crate::project_db::ProjectDatabase::open(&dir.path().join("case.ffxdb")).unwrap();
    let cases = [
        (
            "etc/os-release",
            "NAME=ExampleLinux\n",
            "system.osName",
            "ExampleLinux",
        ),
        (
            "System/Library/CoreServices/SystemVersion.plist",
            r#"<?xml version="1.0"?><plist version="1.0"><dict><key>ProductName</key><string>macOS</string></dict></plist>"#,
            "system.osName",
            "macOS",
        ),
        (
            "ProgramData/Microsoft/Wlansvc/Profiles/Interfaces/adapter/profile.xml",
            "<WLANProfile><name>Lab Network</name></WLANProfile>",
            "system.connectionIds",
            "Lab Network",
        ),
    ];
    let mut records = Vec::new();
    for (relative_path, contents, _, _) in cases {
        let path = dir.path().join(relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        let source: HashSourceInput =
            serde_json::from_value(serde_json::json!({"path": path})).unwrap();
        assert!(is_system_identity_source(&source_input_identity_path(
            &source
        )));
        let (_, record) = tauri::async_runtime::block_on(extract_project_db_artifact_record(
            source,
            None,
            None,
            "  test-extractor  ".to_string(),
        ))
        .unwrap();
        records.push(record);
    }
    persistence::persist_records(&db, None, &records).unwrap();
    assert_eq!(
        db.list_artifacts_by_category("systeminfo", None)
            .unwrap()
            .len(),
        cases.len()
    );
    for (record, (relative_path, _, key, value)) in records.iter().zip(cases) {
        let stored = db.get_artifact(&record.id).unwrap().unwrap();
        assert_eq!(stored.extractor, "test-extractor");
        assert_eq!(
            stored.source_id,
            dir.path().join(relative_path).to_string_lossy()
        );
        let metadata: BTreeMap<String, String> =
            serde_json::from_str(stored.metadata_json.as_deref().unwrap()).unwrap();
        assert_eq!(
            metadata.get(key).map(String::as_str),
            Some(value),
            "{relative_path}"
        );
    }
}
