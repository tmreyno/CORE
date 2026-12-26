// =============================================================================
// CORE-FFX - Forensic File Explorer
// Registry Viewer - Windows Registry hive parsing for forensic analysis
// =============================================================================

use notatin::cell_key_node::CellKeyNode;
use notatin::cell_key_value::{CellKeyValue, CellKeyValueDataTypes};
use notatin::cell_value::CellValue;
use notatin::parser::{Parser, ParserIterator};
use notatin::parser_builder::ParserBuilder;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::error::{DocumentError, DocumentResult};

pub(crate) const MAX_REGISTRY_PREVIEW_BYTES: u64 = 256 * 1024 * 1024;
const MAX_REGISTRY_RESPONSE_SUBKEYS: usize = 10_000;
const MAX_REGISTRY_RESPONSE_VALUES: usize = 10_000;

pub(crate) fn ensure_registry_preview_size_allowed(path: &Path) -> DocumentResult<()> {
    let size = std::fs::metadata(path).map_err(DocumentError::Io)?.len();
    if size > MAX_REGISTRY_PREVIEW_BYTES {
        return Err(DocumentError::Parse(format!(
            "Registry hive too large for preview: {} bytes > {} bytes",
            size, MAX_REGISTRY_PREVIEW_BYTES
        )));
    }
    Ok(())
}

// =============================================================================
// Types
// =============================================================================

/// Registry hive overview information
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryHiveInfo {
    pub path: String,
    pub root_key_name: String,
    pub root_key_path: String,
    pub root_timestamp: Option<String>,
    pub total_keys: usize,
    pub total_values: usize,
    pub root_subkey_count: u32,
    pub root_value_count: u32,
    /// True when key/value counts were capped due to hive size limits
    pub capped: bool,
    /// Unequal sequence numbers. This view shows only the primary hive.
    pub recovery_required: bool,
}

/// A registry key (node) with metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryKey {
    pub name: String,
    pub path: String,
    pub timestamp: Option<String>,
    pub subkey_count: u32,
    pub value_count: u32,
    pub has_subkeys: bool,
}

/// A registry value with its data
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryValue {
    pub name: String,
    pub data_type: String,
    pub data: String,
    pub size: usize,
    pub decode_warning: bool,
}

/// Subkeys response for a given key path
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySubkeysResponse {
    pub parent_path: String,
    pub capped: bool,
    pub subkeys: Vec<RegistryKey>,
}

/// Values response for a given key
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryValuesResponse {
    pub key_path: String,
    pub capped: bool,
    pub values: Vec<RegistryValue>,
}

/// Detailed key info (used for inspector panel)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryKeyInfo {
    pub name: String,
    pub path: String,
    pub pretty_path: String,
    pub timestamp: Option<String>,
    pub subkey_count: u32,
    pub value_count: u32,
    pub values: Vec<RegistryValue>,
    pub subkeys: Vec<RegistryKey>,
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Format a CellKeyValueDataTypes variant to a human-readable string
fn data_type_name(dt: &CellKeyValueDataTypes) -> &'static str {
    match dt {
        CellKeyValueDataTypes::REG_NONE => "REG_NONE",
        CellKeyValueDataTypes::REG_SZ => "REG_SZ",
        CellKeyValueDataTypes::REG_EXPAND_SZ => "REG_EXPAND_SZ",
        CellKeyValueDataTypes::REG_BIN => "REG_BINARY",
        CellKeyValueDataTypes::REG_DWORD => "REG_DWORD",
        CellKeyValueDataTypes::REG_DWORD_BIG_ENDIAN => "REG_DWORD_BIG_ENDIAN",
        CellKeyValueDataTypes::REG_LINK => "REG_LINK",
        CellKeyValueDataTypes::REG_MULTI_SZ => "REG_MULTI_SZ",
        CellKeyValueDataTypes::REG_RESOURCE_LIST => "REG_RESOURCE_LIST",
        CellKeyValueDataTypes::REG_FULL_RESOURCE_DESCRIPTOR => "REG_FULL_RESOURCE_DESCRIPTOR",
        CellKeyValueDataTypes::REG_RESOURCE_REQUIREMENTS_LIST => "REG_RESOURCE_REQUIREMENTS_LIST",
        CellKeyValueDataTypes::REG_QWORD => "REG_QWORD",
        CellKeyValueDataTypes::REG_FILETIME => "REG_FILETIME",
        _ => "REG_UNKNOWN",
    }
}

/// Format a CellValue to a display string
fn format_cell_value(value: &CellValue) -> String {
    match value {
        CellValue::String(s) => s.clone(),
        CellValue::U32(d) => format!("0x{:08x} ({})", d, d),
        CellValue::I32(d) => format!("{}", d),
        CellValue::U64(q) => format!("0x{:016x} ({})", q, q),
        CellValue::I64(q) => format!("{}", q),
        CellValue::MultiString(ms) => ms.join("; "),
        CellValue::Binary(b) => {
            let hex: String = b
                .iter()
                .take(64)
                .map(|byte| format!("{:02x}", byte))
                .collect::<Vec<_>>()
                .chunks(2)
                .map(|pair| pair.join(""))
                .collect::<Vec<_>>()
                .join(" ");
            if b.len() > 64 {
                format!("{} ... ({} bytes)", hex, b.len())
            } else {
                format!("{} ({} bytes)", hex, b.len())
            }
        }
        CellValue::Error => "(error parsing value)".to_string(),
        CellValue::None => "(empty)".to_string(),
    }
}

// The high bit marks inline data. VK size includes stored terminators and any
// padding so it cannot be reconstructed from a decoded string.
fn stored_size(raw: u32) -> usize {
    (raw & 0x7fff_ffff) as usize
}

/// Some custom Registry data types share a low-order type code with an
/// integer. notatin then returns only that integer. Keep the original bytes
/// when an allocated single cell contains the full payload and its prefix
/// matches. Never extend a read into slack, adjacent cells or segmented data.
fn complete_value_bytes(
    source: &mut (impl Read + Seek),
    data_offset: usize,
    declared: usize,
    prefix: &[u8],
) -> Option<Vec<u8>> {
    if prefix.is_empty() || prefix.len() >= declared || declared > 16_344 {
        return None;
    }
    let cell = data_offset.checked_sub(4)?;
    if cell < 4096 + 32 || cell % 8 != 0 {
        return None;
    }
    source.seek(SeekFrom::Start(cell as u64)).ok()?;
    let mut header = [0; 4];
    source.read_exact(&mut header).ok()?;
    let size = i32::from_le_bytes(header).checked_neg()?;
    if size < (4 + declared) as i32 || size % 8 != 0 {
        return None;
    }
    let mut full = vec![0; declared];
    source.read_exact(&mut full).ok()?;
    full.starts_with(prefix).then_some(full)
}

fn value_bytes(val: &CellKeyValue, source: &mut File) -> Vec<u8> {
    let data = val.detail.value_bytes().unwrap_or_default();
    let raw = val.detail.data_size_raw();
    if raw & 0x8000_0000 == 0 && data.len() < stored_size(raw) {
        if let [offset] = val.data_offsets_absolute.as_slice() {
            if let Some(full) = complete_value_bytes(source, *offset, stored_size(raw), &data) {
                return full;
            }
        }
    }
    data
}

fn registry_value(val: &CellKeyValue, source: &mut File) -> RegistryValue {
    let size = stored_size(val.detail.data_size_raw());
    let (content, warnings) = val.get_content();
    let raw_type = val.detail.data_type_raw();
    let type_name = data_type_name(&val.data_type);
    let custom = type_name == "REG_UNKNOWN" || raw_type != val.data_type as u32;
    let incomplete = val.detail.value_bytes().as_ref().map_or(0, Vec::len) != size;
    let decode_warning = warnings.is_some()
        || val.logs.has_logs()
        || incomplete
        || matches!(content, CellValue::Error)
        || (matches!(
            val.data_type,
            CellKeyValueDataTypes::REG_SZ
                | CellKeyValueDataTypes::REG_EXPAND_SZ
                | CellKeyValueDataTypes::REG_LINK
                | CellKeyValueDataTypes::REG_MULTI_SZ
        ) && !size.is_multiple_of(2));
    RegistryValue {
        name: if val.detail.value_name().is_empty() {
            "(Default)".to_string()
        } else {
            val.detail.value_name().to_string()
        },
        data_type: if custom {
            format!("REG_UNKNOWN (0x{raw_type:08x})")
        } else {
            type_name.to_string()
        },
        data: if custom || incomplete {
            format_cell_value(&CellValue::Binary(value_bytes(val, source)))
        } else {
            format_cell_value(&content)
        },
        size,
        decode_warning,
    }
}

fn checked_registry_count_increment(total: usize, count: usize) -> Option<usize> {
    total.checked_add(count)
}

fn registry_response_limit(kind: RegistryResponseKind) -> usize {
    match kind {
        RegistryResponseKind::Subkeys => MAX_REGISTRY_RESPONSE_SUBKEYS,
        RegistryResponseKind::Values => MAX_REGISTRY_RESPONSE_VALUES,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RegistryResponseKind {
    Subkeys,
    Values,
}

/// A zero or negative signed FILETIME is unavailable. Keep all seven decimal
/// places and subtract the epoch offset in signed arithmetic for pre-1970 keys.
fn format_timestamp(filetime: u64) -> Option<String> {
    if filetime == 0 {
        return None;
    }
    let ticks = i64::try_from(filetime).ok()?;
    let dt = chrono::DateTime::from_timestamp(
        ticks / 10_000_000 - 11_644_473_600,
        ((ticks % 10_000_000) * 100) as u32,
    )?;
    Some(format!(
        "{}.{:07} UTC",
        dt.format("%Y-%m-%d %H:%M:%S"),
        ticks % 10_000_000
    ))
}

fn check_base_block(header: &[u8; 512], file_len: u64) -> DocumentResult<bool> {
    let word = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    if &header[..4] != b"regf" || word(28) != 0 {
        return Err(DocumentError::Parse(
            "Expected a primary Registry hive, not a transaction log".into(),
        ));
    }
    let xor = (0..508)
        .step_by(4)
        .fold(0, |sum, offset| sum ^ word(offset));
    let checksum = match xor {
        0 => 1,
        u32::MAX => u32::MAX - 1,
        other => other,
    };
    if checksum != word(508) {
        return Err(DocumentError::Corrupted(
            "Registry header checksum mismatch".into(),
        ));
    }
    let bins = word(40);
    if bins == 0 || bins % 4096 != 0 || file_len < 4096 + u64::from(bins) || word(36) >= bins {
        return Err(DocumentError::Corrupted(
            "Registry hive length or root offset is invalid".into(),
        ));
    }
    Ok(word(4) != word(8))
}

pub(crate) fn open_registry_hive(path: &Path) -> DocumentResult<(Parser, bool)> {
    let (parser, pending, _) = open_source(path)?;
    Ok((parser, pending))
}

fn open_source(path: &Path) -> DocumentResult<(Parser, bool, File)> {
    ensure_registry_preview_size_allowed(path)?;
    let mut file = std::fs::File::open(path)?;
    let mut header = [0; 512];
    file.read_exact(&mut header).map_err(|err| {
        if err.kind() == std::io::ErrorKind::UnexpectedEof {
            DocumentError::Parse("Failed to open registry hive: truncated base block".into())
        } else {
            DocumentError::Io(err)
        }
    })?;
    let recovery_required = check_base_block(&header, file.metadata()?.len())?;
    file.rewind()?;
    let parser = ParserBuilder::from_file(file.try_clone()?)
        .build()
        .map_err(|e| DocumentError::Parse(format!("Failed to open registry hive: {e}")))?;
    Ok((parser, recovery_required, file))
}

fn relative_key_path<'a>(requested: &'a str, root: &str) -> &'a str {
    let path = requested.trim_start_matches(['\\', '/']);
    let (first, tail) = path.split_once('\\').unwrap_or((path, ""));
    if first.eq_ignore_ascii_case(root) {
        tail
    } else {
        path
    }
}

fn read_key(hive_path: &str, key_path: &str) -> DocumentResult<(Parser, CellKeyNode, File)> {
    let (mut parser, _, source) = open_source(Path::new(hive_path))?;
    let mut root = parser
        .get_root_key()
        .map_err(|e| DocumentError::Parse(format!("Failed to read root key: {e}")))?
        .ok_or_else(|| DocumentError::Parse("Registry hive has no root key".into()))?;
    // Tree nodes carry full paths. notatin expects a path relative to the root.
    let relative = relative_key_path(key_path, &root.key_name);
    let key = if relative.is_empty() {
        root
    } else {
        root.get_sub_key_by_path(&mut parser, relative)
            .ok_or_else(|| DocumentError::Parse(format!("Key not found: {key_path}")))?
    };
    if key.value_iter().count() != key.detail.number_of_key_values() as usize {
        return Err(DocumentError::Corrupted(
            "Incomplete Registry value list".into(),
        ));
    }
    Ok((parser, key, source))
}

fn read_children(parser: &mut Parser, key: &mut CellKeyNode) -> DocumentResult<Vec<RegistryKey>> {
    let children = key.read_sub_keys(parser);
    if children.len() != key.detail.number_of_sub_keys() as usize {
        return Err(DocumentError::Corrupted(
            "Incomplete Registry subkey list".into(),
        ));
    }
    Ok(children
        .iter()
        .take(registry_response_limit(RegistryResponseKind::Subkeys))
        .map(|sk| RegistryKey {
            name: sk.key_name.clone(),
            path: sk.path.clone(),
            timestamp: format_timestamp(sk.detail.last_key_written_date_and_time()),
            subkey_count: sk.detail.number_of_sub_keys(),
            value_count: sk.detail.number_of_key_values(),
            has_subkeys: sk.detail.number_of_sub_keys() > 0,
        })
        .collect())
}

fn read_values(key: &CellKeyNode, source: &mut File) -> Vec<RegistryValue> {
    key.value_iter()
        .take(registry_response_limit(RegistryResponseKind::Values))
        .map(|v| registry_value(&v, source))
        .collect()
}

// =============================================================================
// Public API
// =============================================================================

/// Get overview information about a registry hive file
pub fn get_hive_info(path: &str) -> DocumentResult<RegistryHiveInfo> {
    let (mut parser, recovery_required) = open_registry_hive(Path::new(path))?;
    let root_key = parser
        .get_root_key()
        .map_err(|e| DocumentError::Parse(format!("Failed to read root key: {}", e)))?
        .ok_or_else(|| DocumentError::Parse("Registry hive has no root key".to_string()))?;

    let root_key_name = root_key.key_name.clone();
    let root_key_path = root_key.path.clone();
    let root_timestamp = format_timestamp(root_key.detail.last_key_written_date_and_time());
    let root_subkey_count = root_key.detail.number_of_sub_keys();
    let root_value_count = root_key.detail.number_of_key_values();

    // Count from the same file snapshot as the root and header.
    let mut total_keys: usize = 0;
    let mut total_values: usize = 0;

    let mut capped = false;

    let mut expected_keys = 1u64;
    for key in ParserIterator::new(&parser).iter() {
        if total_keys == 100_000 {
            capped = true;
            break;
        }
        if total_keys == 0 && key.file_offset_absolute != root_key.file_offset_absolute {
            return Err(DocumentError::Corrupted(
                "Registry iterator root differs from header".into(),
            ));
        }
        expected_keys += u64::from(key.detail.number_of_sub_keys());
        let Some(next_keys) = checked_registry_count_increment(total_keys, 1) else {
            capped = true;
            break;
        };
        total_keys = next_keys;

        let value_count = key.value_iter().count();
        if value_count != key.detail.number_of_key_values() as usize {
            return Err(DocumentError::Corrupted(
                "Incomplete Registry value list".into(),
            ));
        }
        let Some(next_values) = checked_registry_count_increment(total_values, value_count) else {
            capped = true;
            break;
        };
        total_values = next_values;
    }
    if !capped && total_keys as u64 != expected_keys {
        return Err(DocumentError::Corrupted(
            "Incomplete Registry key traversal".into(),
        ));
    }

    Ok(RegistryHiveInfo {
        path: path.to_string(),
        root_key_name,
        root_key_path,
        root_timestamp,
        total_keys,
        total_values,
        root_subkey_count,
        root_value_count,
        capped,
        recovery_required,
    })
}

/// Get the immediate subkeys of a key at the given path
pub fn get_subkeys(hive_path: &str, key_path: &str) -> DocumentResult<RegistrySubkeysResponse> {
    let (mut parser, mut key, _) = read_key(hive_path, key_path)?;
    let subkeys = read_children(&mut parser, &mut key)?;
    Ok(RegistrySubkeysResponse {
        parent_path: key.path.clone(),
        capped: subkeys.len() < key.detail.number_of_sub_keys() as usize,
        subkeys,
    })
}

/// Get the values of a key at the given path.
pub fn get_values(hive_path: &str, key_path: &str) -> DocumentResult<RegistryValuesResponse> {
    let (_, key, mut source) = read_key(hive_path, key_path)?;
    let values = read_values(&key, &mut source);
    Ok(RegistryValuesResponse {
        key_path: key.path.clone(),
        capped: values.len() < key.detail.number_of_key_values() as usize,
        values,
    })
}

/// Get detailed information about a specific key including both subkeys and values.
pub fn get_key_info(hive_path: &str, key_path: &str) -> DocumentResult<RegistryKeyInfo> {
    let (mut parser, mut key, mut source) = read_key(hive_path, key_path)?;
    Ok(RegistryKeyInfo {
        name: key.key_name.clone(),
        path: key.path.clone(),
        pretty_path: key.get_pretty_path().to_string(),
        timestamp: format_timestamp(key.detail.last_key_written_date_and_time()),
        subkey_count: key.detail.number_of_sub_keys(),
        value_count: key.detail.number_of_key_values(),
        values: read_values(&key, &mut source),
        subkeys: read_children(&mut parser, &mut key)?,
    })
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn recovers_numeric_prefix_and_custom_tail_only_in_allocated_cell() {
        let mut data = vec![0u8; 4128];
        data.extend((-16i32).to_le_bytes());
        data.extend(0u8..12);
        let mut input = std::io::Cursor::new(data);
        assert_eq!(
            complete_value_bytes(&mut input, 4132, 12, &[0, 1, 2, 3]),
            Some((0..12).collect())
        );
        assert!(complete_value_bytes(&mut input, 4132, 12, &[99]).is_none());
        assert!(complete_value_bytes(&mut input, 4132, 13, &[0]).is_none());
        assert!(complete_value_bytes(&mut input, 4132, 16345, &[0]).is_none());
        input.get_mut()[4128..4132].copy_from_slice(&16i32.to_le_bytes());
        assert!(complete_value_bytes(&mut input, 4132, 12, &[0]).is_none());
    }

    #[test]
    fn test_format_timestamp_valid() {
        // 2024-01-01 00:00:00 UTC
        // Unix: 1704067200s
        // FILETIME: (1704067200 + 11644473600) * 10_000_000
        let filetime = (1704067200u64 + 11_644_473_600u64) * 10_000_000u64;
        let result = format_timestamp(filetime);
        assert!(result.is_some());
        assert!(result.unwrap().contains("2024-01-01"));
    }

    #[test]
    fn test_format_timestamp_zero() {
        assert_eq!(format_timestamp(0), None);
    }

    #[test]
    fn test_data_type_name_sz() {
        assert_eq!(data_type_name(&CellKeyValueDataTypes::REG_SZ), "REG_SZ");
    }

    #[test]
    fn test_data_type_name_dword() {
        assert_eq!(
            data_type_name(&CellKeyValueDataTypes::REG_DWORD),
            "REG_DWORD"
        );
    }

    #[test]
    fn test_data_type_name_binary() {
        assert_eq!(
            data_type_name(&CellKeyValueDataTypes::REG_BIN),
            "REG_BINARY"
        );
    }

    #[test]
    fn test_data_type_name_multi_sz() {
        assert_eq!(
            data_type_name(&CellKeyValueDataTypes::REG_MULTI_SZ),
            "REG_MULTI_SZ"
        );
    }

    #[test]
    fn test_data_type_name_qword() {
        assert_eq!(
            data_type_name(&CellKeyValueDataTypes::REG_QWORD),
            "REG_QWORD"
        );
    }

    #[test]
    fn test_data_type_name_none() {
        assert_eq!(data_type_name(&CellKeyValueDataTypes::REG_NONE), "REG_NONE");
    }

    #[test]
    fn test_format_cell_value_string() {
        let val = CellValue::String("Hello World".to_string());
        assert_eq!(format_cell_value(&val), "Hello World");
    }

    #[test]
    fn test_format_cell_value_dword() {
        let val = CellValue::U32(42);
        let formatted = format_cell_value(&val);
        assert!(formatted.contains("0x0000002a"));
        assert!(formatted.contains("42"));
    }

    #[test]
    fn test_format_cell_value_qword() {
        let val = CellValue::U64(255);
        let formatted = format_cell_value(&val);
        assert!(formatted.contains("0x00000000000000ff"));
        assert!(formatted.contains("255"));
    }

    #[test]
    fn test_format_cell_value_multi_string() {
        let val = CellValue::MultiString(vec!["one".to_string(), "two".to_string()]);
        assert_eq!(format_cell_value(&val), "one; two");
    }

    #[test]
    fn test_format_cell_value_binary_short() {
        let val = CellValue::Binary(vec![0xDE, 0xAD, 0xBE, 0xEF]);
        let formatted = format_cell_value(&val);
        assert!(formatted.contains("dead"));
        assert!(formatted.contains("4 bytes"));
    }

    #[test]
    fn test_format_cell_value_binary_long() {
        let data: Vec<u8> = (0..128).collect();
        let val = CellValue::Binary(data);
        let formatted = format_cell_value(&val);
        assert!(formatted.contains("... (128 bytes)"));
    }

    #[test]
    fn test_format_cell_value_none() {
        let val = CellValue::None;
        assert_eq!(format_cell_value(&val), "(empty)");
    }

    #[test]
    fn test_format_cell_value_error() {
        let val = CellValue::Error;
        assert_eq!(format_cell_value(&val), "(error parsing value)");
    }

    #[test]
    fn stored_sizes_preserve_terminators_and_resident_flag() {
        assert_eq!(stored_size(0x8000_0004), 4);
        assert_eq!(stored_size(0x8000_0000), 0);
        assert_eq!(stored_size(12), 12);
    }

    #[test]
    fn key_paths_handle_full_relative_and_similar_names() {
        assert_eq!(relative_key_path(r"\Hive\Key", "Hive"), "Key");
        assert_eq!(relative_key_path(r"Hive\Sub\Key", "Hive"), r"Sub\Key");
        assert_eq!(relative_key_path(r"\Hive", "Hive"), "");
        assert_eq!(relative_key_path(r"Hive2\Key", "Hive"), r"Hive2\Key");
    }

    #[test]
    fn timestamps_are_precise_and_support_pre_unix_dates() {
        assert_eq!(
            format_timestamp(116_444_735_999_999_999).as_deref(),
            Some("1969-12-31 23:59:59.9999999 UTC")
        );
        assert_eq!(
            format_timestamp(116_444_736_000_000_001).as_deref(),
            Some("1970-01-01 00:00:00.0000001 UTC")
        );
        assert_eq!(format_timestamp(u64::MAX), None);
    }

    #[test]
    fn rejects_bad_checksum_and_truncation_flags_pending_transactions() {
        let mut header = [0; 512];
        header[..4].copy_from_slice(b"regf");
        header[4] = 2;
        header[8] = 1;
        header[36] = 32;
        header[41] = 16;
        let checksum = u32::from_le_bytes(*b"regf") ^ 2 ^ 1 ^ 32 ^ 4096;
        header[508..].copy_from_slice(&checksum.to_le_bytes());
        assert!(check_base_block(&header, 8192).unwrap());
        assert!(check_base_block(&header, 8191).is_err());
        header[4] ^= 1;
        assert!(check_base_block(&header, 8192).is_err());
        header[28] = 6;
        assert!(check_base_block(&header, 8192).is_err());
    }

    #[test]
    fn checked_registry_count_increment_rejects_overflow() {
        assert_eq!(checked_registry_count_increment(usize::MAX, 1), None);
        assert_eq!(checked_registry_count_increment(41, 1), Some(42));
    }

    #[test]
    fn registry_response_limits_are_bounded() {
        assert_eq!(
            registry_response_limit(RegistryResponseKind::Subkeys),
            MAX_REGISTRY_RESPONSE_SUBKEYS
        );
        assert_eq!(
            registry_response_limit(RegistryResponseKind::Values),
            MAX_REGISTRY_RESPONSE_VALUES
        );
    }

    #[test]
    fn registry_response_limits_can_cap_iterators() {
        let limit = registry_response_limit(RegistryResponseKind::Values);
        let count = (0..limit + 32).take(limit).count();

        assert_eq!(count, MAX_REGISTRY_RESPONSE_VALUES);
    }

    #[test]
    fn test_get_hive_info_nonexistent() {
        let result = get_hive_info("/nonexistent/file.dat");
        assert!(result.is_err());
    }

    #[test]
    fn registry_preview_rejects_sparse_oversized_hive_before_open() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        tmp.write_all(b"regf").unwrap();
        tmp.as_file_mut()
            .set_len(MAX_REGISTRY_PREVIEW_BYTES + 1)
            .unwrap();

        let err = get_hive_info(&tmp.path().to_string_lossy()).unwrap_err();

        assert!(err.to_string().contains("Registry hive too large"));
    }

    #[test]
    fn test_get_subkeys_nonexistent() {
        let result = get_subkeys("/nonexistent/file.dat", "\\");
        assert!(result.is_err());
    }

    #[test]
    fn test_get_values_nonexistent() {
        let result = get_values("/nonexistent/file.dat", "\\");
        assert!(result.is_err());
    }

    #[test]
    fn test_get_key_info_nonexistent() {
        let result = get_key_info("/nonexistent/file.dat", "\\");
        assert!(result.is_err());
    }
}
