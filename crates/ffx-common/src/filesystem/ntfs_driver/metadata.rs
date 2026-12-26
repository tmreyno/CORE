//! Per-record NTFS metadata. Do not substitute directory index timestamps for MFT attributes.
use super::{NtfsIoWrapper, VfsError};
use ntfs::{
    attribute_value::NtfsAttributeValue, structured_values::NtfsFileName, NtfsAttributeType,
    NtfsFile,
};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NtfsMetadata {
    pub record: u64,
    pub sequence: u16,
    pub reference_count: u16,
    pub standard_information: Option<NtfsTimes>,
    pub file_name: Option<NtfsTimes>,
    pub namespace: Option<u8>,
    pub reparse_point: bool,
    pub streams: Vec<NtfsStream>,
}

/// Raw FILETIMEs as decimal strings on the wire to avoid JavaScript rounding.
#[derive(Debug, Clone, Serialize)]
pub struct NtfsTimes {
    #[serde(serialize_with = "decimal")]
    pub created: u64,
    #[serde(serialize_with = "decimal")]
    pub modified: u64,
    #[serde(serialize_with = "decimal")]
    pub accessed: u64,
    #[serde(serialize_with = "decimal")]
    pub changed: u64,
}

fn decimal<S: serde::Serializer>(value: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(value)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NtfsStream {
    /// An empty name identifies the default data stream.
    pub name: String,
    pub size: u64,
    pub resident: bool,
    /// Physical bytes in non-sparse runs. Unknown for multi-extent attribute lists.
    pub allocated_bytes: Option<u64>,
}

pub(super) fn unix_ns(ticks: u64) -> Option<i64> {
    // Zero means unspecified. Keep unrepresentable values in the raw record.
    if ticks == 0 {
        return None;
    }
    i64::try_from((i128::from(ticks) - 116_444_736_000_000_000) * 100).ok()
}

fn metadata_error(e: ntfs::NtfsError) -> VfsError {
    VfsError::IoError(format!("Invalid NTFS attribute: {e}"))
}

pub(super) fn read_metadata(
    entry: &NtfsFile<'_>,
    io: &mut NtfsIoWrapper,
    parent: Option<u64>,
    name: &str,
) -> Result<NtfsMetadata, VfsError> {
    let standard_information = entry.info().ok().map(|s| NtfsTimes {
        created: s.creation_time().nt_timestamp(),
        modified: s.modification_time().nt_timestamp(),
        accessed: s.access_time().nt_timestamp(),
        changed: s.mft_record_modification_time().nt_timestamp(),
    });
    let mut metadata = NtfsMetadata {
        record: entry.file_record_number(),
        sequence: entry.sequence_number(),
        reference_count: entry.hard_link_count(),
        standard_information,
        file_name: None,
        namespace: None,
        reparse_point: false,
        streams: Vec::new(),
    };
    let mut attributes = entry.attributes();
    while let Some(item) = attributes.next(io) {
        let item = item.map_err(metadata_error)?;
        let attr = item.to_attribute().map_err(metadata_error)?;
        match attr.ty().map_err(metadata_error)? {
            NtfsAttributeType::FileName => {
                let f = attr
                    .structured_value::<_, NtfsFileName>(io)
                    .map_err(metadata_error)?;
                if parent == Some(f.parent_directory_reference().file_record_number())
                    && f.name().to_string_lossy() == name
                {
                    metadata.namespace = Some(f.namespace() as u8);
                    metadata.file_name = Some(NtfsTimes {
                        created: f.creation_time().nt_timestamp(),
                        modified: f.modification_time().nt_timestamp(),
                        accessed: f.access_time().nt_timestamp(),
                        changed: f.mft_record_modification_time().nt_timestamp(),
                    });
                }
            }
            NtfsAttributeType::ReparsePoint => metadata.reparse_point = true,
            NtfsAttributeType::Data => {
                let allocated_bytes = match attr.value(io).map_err(metadata_error)? {
                    NtfsAttributeValue::Resident(_) => None,
                    NtfsAttributeValue::AttributeListNonResident(_) => None,
                    NtfsAttributeValue::NonResident(v) => {
                        let mut bytes = 0u64;
                        for run in v.data_runs() {
                            let run = run.map_err(metadata_error)?;
                            if run.data_position().value().is_some() {
                                bytes =
                                    bytes.checked_add(run.allocated_size()).ok_or_else(|| {
                                        VfsError::IoError("NTFS allocation overflow".into())
                                    })?;
                            }
                        }
                        Some(bytes)
                    }
                };
                metadata.streams.push(NtfsStream {
                    name: attr.name().map_err(metadata_error)?.to_string_lossy(),
                    size: attr.value_length(),
                    resident: attr.is_resident(),
                    allocated_bytes,
                });
            }
            _ => {}
        }
    }
    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filetime_keeps_subsecond_precision_without_wrapping() {
        let epoch = 116_444_736_000_000_000;
        assert_eq!(unix_ns(epoch - 1), Some(-100));
        assert_eq!(unix_ns(epoch), Some(0));
        assert_eq!(unix_ns(epoch + 1), Some(100));
        assert_eq!(unix_ns(0), None);
        assert_eq!(unix_ns(u64::MAX), None);
        let times = NtfsTimes {
            created: epoch + 1,
            modified: epoch,
            accessed: 0,
            changed: u64::MAX,
        };
        let value = serde_json::to_value(times).unwrap();
        assert_eq!(value["created"], "116444736000000001");
        assert_eq!(value["changed"], u64::MAX.to_string());
    }
}
