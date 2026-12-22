// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::{
    artifact_extension_matches, insert_joined_metadata, insert_optional_metadata,
    truncate_metadata_value, MAX_SYSTEM_IDENTITY_LIST_ITEMS,
};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{read_range_fully, NormalizedArtifact};
use crate::viewer::document::exif::{
    ensure_exif_size_allowed, extract_exif_from_reader, ExifMetadata,
};
use std::collections::BTreeMap;
use std::io::Cursor;

const IMAGE_ARTIFACT_SOURCE_MAX_BYTES: u64 = 100 * 1024 * 1024;

pub(super) async fn enrich_image_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    if !is_image_artifact(artifact) {
        return Ok(());
    }

    let source = source.clone();
    let metadata_result =
        tauri::async_runtime::spawn_blocking(move || image_artifact_metadata_from_source(&source))
            .await
            .map_err(|e| format!("Image artifact metadata task failed: {e}"))?;

    match metadata_result {
        Ok(metadata) => {
            artifact.metadata.extend(metadata);
        }
        Err(error) => {
            artifact.metadata.insert(
                "image.analysisStatus".to_string(),
                "unavailable".to_string(),
            );
            artifact.metadata.insert(
                "image.analysisError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    Ok(())
}

pub(super) fn is_image_artifact(artifact: &NormalizedArtifact) -> bool {
    artifact.category == "image"
        || artifact
            .mime_type
            .as_deref()
            .is_some_and(|mime| mime.starts_with("image/"))
        || artifact_extension_matches(
            artifact,
            &[
                "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "ico", "heic", "heif",
                "avif", "raw", "cr2", "nef", "arw", "dng", "orf", "rw2",
            ],
        )
}

fn image_artifact_metadata_from_source(
    source: &HashSourceInput,
) -> Result<BTreeMap<String, String>, String> {
    let byte_source = open_hash_source(source)?;
    let source_id = byte_source.source_ref().display_id();
    let size = byte_source.len().map_err(|e| e.to_string())?;
    if size > IMAGE_ARTIFACT_SOURCE_MAX_BYTES {
        return Err(format!(
            "Image artifact source is too large for metadata extraction: {size} bytes > {IMAGE_ARTIFACT_SOURCE_MAX_BYTES} bytes"
        ));
    }

    let read_len = usize::try_from(size)
        .map_err(|_| format!("Image artifact source size does not fit this platform: {size}"))?;
    let data = if read_len > 0 {
        read_range_fully(byte_source.as_ref(), 0, read_len).map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };

    let mut metadata = BTreeMap::new();
    match image_dimensions_from_bytes(&data) {
        Ok((width, height)) => {
            metadata.insert("image.analysisStatus".to_string(), "parsed".to_string());
            metadata.insert("image.width".to_string(), width.to_string());
            metadata.insert("image.height".to_string(), height.to_string());
            metadata.insert(
                "image.pixelCount".to_string(),
                u64::from(width)
                    .saturating_mul(u64::from(height))
                    .to_string(),
            );
        }
        Err(error) => {
            metadata.insert(
                "image.dimensionStatus".to_string(),
                "unavailable".to_string(),
            );
            metadata.insert(
                "image.dimensionError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    if ensure_exif_size_allowed(size).is_ok() {
        match extract_exif_from_reader(source_id, Cursor::new(data.as_slice())) {
            Ok(exif) => {
                metadata.extend(image_artifact_metadata_from_exif(&exif));
            }
            Err(error) => {
                metadata.insert("exif.analysisStatus".to_string(), "unavailable".to_string());
                metadata.insert(
                    "exif.analysisError".to_string(),
                    truncate_metadata_value(&error.to_string(), 180),
                );
            }
        }
    }

    Ok(metadata)
}

fn image_dimensions_from_bytes(data: &[u8]) -> Result<(u32, u32), String> {
    image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())
}

pub(super) fn image_artifact_metadata_from_exif(info: &ExifMetadata) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert("exif.analysisStatus".to_string(), "parsed".to_string());
    insert_optional_metadata(&mut metadata, "exif.make", info.make.as_deref());
    insert_optional_metadata(&mut metadata, "exif.model", info.model.as_deref());
    insert_optional_metadata(&mut metadata, "exif.software", info.software.as_deref());
    insert_optional_metadata(&mut metadata, "exif.lensModel", info.lens_model.as_deref());
    insert_optional_metadata(
        &mut metadata,
        "exif.exposureTime",
        info.exposure_time.as_deref(),
    );
    insert_optional_metadata(&mut metadata, "exif.fNumber", info.f_number.as_deref());
    insert_optional_metadata(
        &mut metadata,
        "exif.focalLength",
        info.focal_length.as_deref(),
    );
    insert_optional_metadata(&mut metadata, "exif.flash", info.flash.as_deref());
    insert_optional_metadata(
        &mut metadata,
        "exif.dateTimeOriginal",
        info.date_time_original.as_deref(),
    );
    insert_optional_metadata(
        &mut metadata,
        "exif.dateTimeDigitized",
        info.date_time_digitized.as_deref(),
    );
    insert_optional_metadata(&mut metadata, "exif.dateTime", info.date_time.as_deref());
    insert_optional_metadata(
        &mut metadata,
        "exif.gpsTimestamp",
        info.gps_timestamp.as_deref(),
    );
    insert_optional_metadata(
        &mut metadata,
        "exif.colorSpace",
        info.color_space.as_deref(),
    );
    insert_optional_metadata(
        &mut metadata,
        "exif.imageUniqueId",
        info.image_unique_id.as_deref(),
    );
    insert_optional_metadata(&mut metadata, "exif.ownerName", info.owner_name.as_deref());
    insert_optional_metadata(
        &mut metadata,
        "exif.serialNumber",
        info.serial_number.as_deref(),
    );
    if let Some(iso) = info.iso {
        metadata.insert("exif.iso".to_string(), iso.to_string());
    }
    if let Some(width) = info.width {
        metadata.insert("exif.width".to_string(), width.to_string());
    }
    if let Some(height) = info.height {
        metadata.insert("exif.height".to_string(), height.to_string());
    }
    if let Some(orientation) = info.orientation {
        metadata.insert("exif.orientation".to_string(), orientation.to_string());
    }
    if let Some(gps) = &info.gps {
        metadata.insert("exif.gpsLatitude".to_string(), gps.latitude.to_string());
        metadata.insert("exif.gpsLongitude".to_string(), gps.longitude.to_string());
        if let Some(altitude) = gps.altitude {
            metadata.insert("exif.gpsAltitude".to_string(), altitude.to_string());
        }
    }
    metadata.insert(
        "exif.rawTagCount".to_string(),
        info.raw_tags.len().to_string(),
    );
    if !info.raw_tags.is_empty() {
        let raw_tags: Vec<String> = info
            .raw_tags
            .iter()
            .take(MAX_SYSTEM_IDENTITY_LIST_ITEMS)
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        insert_joined_metadata(&mut metadata, "exif.rawTags", &raw_tags);
    }

    metadata
}
