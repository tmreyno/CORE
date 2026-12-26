// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details

//! Emit both observations on a physical EVTX record. A forwarded event can
//! have a different creation time and System record ID from its envelope.

use super::super::evtx::decode::{scan, Event};
use super::Emit;
use std::cell::Cell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

fn created_ticks(event: &Event) -> Option<i64> {
    let nanos = event.created.timestamp_subsec_nanos();
    // Refuse leap seconds and fractional precision that cannot be represented
    // by FILETIME. Rounding would create a spurious coincidence.
    if nanos >= 1_000_000_000 || !nanos.is_multiple_of(100) {
        return None;
    }
    (event.created.timestamp() + 11_644_473_600)
        .checked_mul(10_000_000)?
        .checked_add(i64::from(nanos / 100))
}

fn observations(event: &Event, emit: &mut Emit<'_>, skipped: &mut u64) -> Result<(), String> {
    let record = format!("offset={} record={}", event.offset, event.record_id);
    let detail = format!(
        "Provider {} | Channel {} | Event ID {} | System record {}",
        serde_json::Value::String(event.provider.clone()),
        serde_json::Value::String(event.channel.clone()),
        event.event_id,
        event.system_id
    );
    for (kind, ticks) in [
        ("evtx.created", created_ticks(event)),
        ("evtx.written", i64::try_from(event.written_ticks).ok()),
    ] {
        // FILETIME zero is unavailable. Restrict civil years to 1601..=9999.
        if let Some(t) = ticks.filter(|n| (1..2_650_467_744_000_000_000).contains(n)) {
            emit(t, kind, &record, &detail)?;
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}

/// The caller must roll back this source on failure. The decoder checks the
/// full record range and chunk consistency after visiting individual records.
pub(super) fn collect(path: &Path, emit: &mut Emit<'_>) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut skipped = 0;
    let failed = Cell::new(false);
    let mut result = Ok(());
    let summary = scan(
        size,
        |offset, n| {
            if failed.get() {
                return Err("EVTX timeline interrupted".into());
            }
            let mut bytes = vec![0; n];
            file.seek(SeekFrom::Start(offset))
                .and_then(|_| file.read_exact(&mut bytes))
                .map_err(|e| e.to_string())?;
            Ok(bytes)
        },
        |event| {
            if !failed.get() {
                result = observations(event, emit, &mut skipped);
                failed.set(result.is_err());
            }
        },
    );
    result?;
    let fields = summary?;
    let mut warnings = Vec::new();
    match fields.get("evtx.status").map(String::as_str) {
        Some("parsed") => {}
        Some("partial") => warnings.push(format!(
            "Physical EVTX records only ({})",
            fields
                .get("evtx.reason")
                .map_or("incomplete", String::as_str)
        )),
        Some("oversized") => warnings.push("EVTX exceeds parser size limit, skipped".into()),
        _ => return Err("No EVTX parse status".into()),
    }
    if skipped > 0 {
        warnings.push(format!(
            "Skipped {skipped} unavailable or unrepresentable EVTX timestamps"
        ));
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> Event {
        Event {
            offset: 4608,
            length: 512,
            record_id: 9_007_199_254_740_993,
            written_ticks: 116_444_736_000_000_002,
            event_id: 4624,
            system_id: 17,
            created: "1969-12-31T16:00:00.0000001-08:00".parse().unwrap(),
            provider: "Synthetic".into(),
            channel: "Audit".into(),
            computer: "TEST".into(),
        }
    }

    #[test]
    fn distinguishes_written_time_and_system_id_without_rounding() {
        let mut rows = Vec::new();
        let mut skipped = 0;
        observations(
            &event(),
            &mut |ticks, kind, record, detail| {
                assert_eq!(record, "offset=4608 record=9007199254740993");
                assert_eq!(
                    detail,
                    r#"Provider "Synthetic" | Channel "Audit" | Event ID 4624 | System record 17"#
                );
                rows.push((kind.to_string(), ticks));
                Ok(())
            },
            &mut skipped,
        )
        .unwrap();
        assert_eq!(skipped, 0);
        assert_eq!(
            rows,
            [
                ("evtx.created".to_string(), 116_444_736_000_000_001),
                ("evtx.written".to_string(), 116_444_736_000_000_002)
            ]
        );
    }

    #[test]
    fn preserves_coincident_observations_and_propagates_emit_failure() {
        let mut event = event();
        event.written_ticks -= 1;
        let mut emitted = 0;
        let err = observations(
            &event,
            &mut |ticks, _, _, _| {
                emitted += 1;
                assert_eq!(ticks, 116_444_736_000_000_001);
                if emitted == 2 {
                    return Err("cancelled".into());
                }
                Ok(())
            },
            &mut 0,
        )
        .unwrap_err();
        assert_eq!(err, "cancelled");
        assert_eq!(emitted, 2);
    }

    #[test]
    fn skips_sentinel_and_unrepresentable_subtick() {
        let mut event = event();
        event.written_ticks = 0;
        event.created = "2024-01-01T00:00:00.123456789Z".parse().unwrap();
        let mut skipped = 0;
        observations(&event, &mut |_, _, _, _| panic!(), &mut skipped).unwrap();
        assert_eq!(skipped, 2);
    }
}
