//! Live Registry keys have a last-write time. Values have no separate timestamp.

use super::Emit;
use crate::viewer::document::registry_viewer::open_registry_hive;
use notatin::parser::ParserIterator;
use std::{fs::File, io::Read, path::Path};

// Inclusive FILETIME bound for four-digit UTC years.
const MAX_TICKS: u64 = 2_650_467_743_999_999_999;

/// Read a staged hive. The caller must discard the source's events on error,
/// including when a broken child link is discovered late in the traversal.
pub(super) fn collect(path: &Path, emit: &mut Emit<'_>) -> Result<Vec<String>, String> {
    let mut header = [0; 44];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|e| format!("Cannot read Registry header: {e}"))?;
    let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    if &header[..4] == b"regf" && matches!(word(28), 1 | 2 | 6) {
        return Ok(vec![
            "Registry transaction log excluded. No log replay performed.".into(),
        ]);
    }

    // Shared header checksum, bounds and size checks. The preview's row caps
    // do not apply here. ParserIterator visits live keys in the primary only.
    let (parser, pending) = open_registry_hive(path).map_err(|e| e.to_string())?;
    let mut caveats = Vec::new();
    if pending {
        caveats.push("Pending Registry transaction. Primary hive times are provisional.".into());
    }
    let mut expected = 1_u64;
    let mut visited = 0_u64;
    let mut missing = 0_u64;
    let end = 4096 + u64::from(word(40));
    for key in ParserIterator::new(&parser).iter() {
        // Absolute byte offset points to the cell size field before the nk signature.
        let offset = key.file_offset_absolute as u64;
        let size = key.detail.size();
        if (visited == 0 && offset != 4096 + u64::from(word(36)))
            || size >= 0
            || offset + u64::from(size.unsigned_abs()) > end
            || key.cell_sub_key_offsets_absolute.len() != key.detail.number_of_sub_keys() as usize
        {
            return Err(format!(
                "Invalid Registry key or child list at offset {offset}"
            ));
        }
        visited += 1;
        expected += u64::from(key.detail.number_of_sub_keys());
        let ticks = key.detail.last_key_written_date_and_time();
        if !(1..=MAX_TICKS).contains(&ticks) {
            missing += 1;
            continue;
        }
        emit(
            ticks as i64,
            "registry.key_write",
            &format!("nk@{offset}"),
            &key.path,
        )?;
    }
    if visited != expected {
        return Err(format!(
            "Incomplete Registry traversal ({visited} of {expected} keys)"
        ));
    }
    if missing > 0 {
        caveats.push(format!(
            "Skipped {missing} Registry keys with zero or out-of-range FILETIME."
        ));
    }
    Ok(caveats)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One allocated compressed-name root at offset 4096 + 32.
    fn one_key_hive(ticks: u64) -> Vec<u8> {
        let mut h = vec![0_u8; 8192];
        h[..4].copy_from_slice(b"regf");
        for (at, word) in [
            (4, 2_u32),
            (8, 1),
            (20, 1),
            (24, 5),
            (32, 1),
            (36, 32),
            (40, 4096),
            (44, 1),
            (4104, 4096),
            (4216, 8192 - 4216),
        ] {
            h[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        let checksum = h[..508]
            .as_chunks::<4>()
            .0
            .iter()
            .fold(0, |n, word| n ^ u32::from_le_bytes(*word));
        h[508..512].copy_from_slice(&checksum.to_le_bytes());
        h[4096..4100].copy_from_slice(b"hbin");
        let cell = &mut h[4128..4216];
        cell[..4].copy_from_slice(&(-88_i32).to_le_bytes());
        cell[4..8].copy_from_slice(b"nk\x2c\x00");
        cell[8..16].copy_from_slice(&ticks.to_le_bytes());
        cell[20..24].fill(0xff);
        cell[32..40].fill(0xff);
        cell[44..56].fill(0xff);
        cell[76] = 4;
        cell[80..84].copy_from_slice(b"Root");
        h
    }

    #[test]
    fn live_key_keeps_exact_ticks_and_offset_and_honors_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hive");
        let ticks = 116_444_735_999_999_999;
        std::fs::write(&path, one_key_hive(ticks)).unwrap();
        let mut count = 0;
        let warnings = collect(&path, &mut |time, kind, record, detail| {
            assert_eq!(time, ticks as i64);
            assert_eq!(
                (kind, record, detail),
                ("registry.key_write", "nk@4128", r"\Root")
            );
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 1);
        assert!(warnings[0].contains("provisional"));
        assert_eq!(
            collect(&path, &mut |_, _, _, _| Err("cancelled".into())).unwrap_err(),
            "cancelled"
        );
        for invalid in [0, MAX_TICKS + 1, u64::MAX] {
            std::fs::write(&path, one_key_hive(invalid)).unwrap();
            let warnings = collect(&path, &mut |_, _, _, _| panic!("invalid timestamp")).unwrap();
            assert!(warnings.iter().any(|w| w.contains("Skipped 1")));
        }
    }

    #[test]
    fn transaction_logs_are_never_primary_hives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy");
        let mut header = [0; 512];
        header[..4].copy_from_slice(b"regf");
        for kind in [1, 2, 6, 0, 99] {
            header[28] = kind;
            std::fs::write(&path, header).unwrap();
            let result = collect(&path, &mut |_, _, _, _| panic!("unexpected key"));
            if matches!(kind, 1 | 2 | 6) {
                assert!(result.unwrap()[0].contains("transaction log"));
            } else {
                assert!(result.is_err());
            }
        }
    }
}
