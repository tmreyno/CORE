// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details

//! Count physical records up to each chunk's free-space boundary. Disable recovery
//! so stale BinXML in slack cannot turn into an event. Verify the record framing
//! independently, as the decoder can resynchronize after damage.

use chrono::{DateTime, SecondsFormat, Utc};
use evtx::{ChunkFlags, EvtxChunkData, EvtxFileHeader, EvtxRecord, HeaderFlags, ParserSettings};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

const HEADER: usize = 4096;
const CHUNK: usize = 65536;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
const SAMPLE: u64 = 3;
type Metadata = BTreeMap<String, String>;

#[derive(Default)]
struct Summary {
    chunks: u64,
    dirty_chunks: u64,
    records: u64,
    id_differences: u64,
    digest: Sha256,
    metadata: Metadata,
    ranges: Vec<(u64, u64)>,
}

// Keep the record envelope distinct from Event/System. A forwarded event can
// preserve another machine's EventRecordID and TimeCreated.
pub struct Event {
    pub offset: u64,
    pub length: usize,
    pub record_id: u64,
    pub written_ticks: u64,
    pub event_id: u16,
    pub system_id: u64,
    pub created: DateTime<Utc>,
    pub provider: String,
    pub channel: String,
    pub computer: String,
}

fn number(value: &Value) -> Result<u64, String> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .ok_or_else(|| "Invalid or missing EVTX numeric field".to_owned())
}

fn text(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Missing EVTX system field".to_owned())
}

fn created_time(value: &str, offset: u64) -> Result<DateTime<Utc>, String> {
    // BinXML can carry an inline text timestamp. Chrono silently discards
    // digits beyond nanoseconds, which can turn a sub-tick value into a tie.
    if value.split_once('.').is_some_and(|(_, fraction)| {
        fraction
            .bytes()
            .take_while(u8::is_ascii_digit)
            .skip(9)
            .any(|b| b != b'0')
    }) {
        return Err(format!("Unrepresentable EVTX TimeCreated at {offset}"));
    }
    DateTime::parse_from_rfc3339(value)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| format!("Invalid TimeCreated at {offset}"))
}

fn decode(record: EvtxRecord<'_>, offset: u64, length: usize) -> Result<Event, String> {
    let written_ticks = record.filetime.0;
    if record.filetime.to_timestamp().is_none() {
        return Err(format!("Invalid event header timestamp at {offset}"));
    }
    let rendered = record
        .into_json_value()
        .map_err(|_| format!("Invalid BinXML at {offset}"))?;
    let sys = &rendered.data["Event"]["System"];
    let created = created_time(&text(&sys["TimeCreated_attributes"]["SystemTime"])?, offset)?;
    Ok(Event {
        offset,
        length,
        record_id: rendered.event_record_id,
        written_ticks,
        event_id: number(&sys["EventID"])?
            .try_into()
            .map_err(|_| "EventID exceeds 16 bits")?,
        system_id: number(&sys["EventRecordID"])?,
        created,
        provider: text(&sys["Provider_attributes"]["Name"])?,
        channel: text(&sys["Channel"])?,
        computer: text(&sys["Computer"])?,
    })
}

impl Summary {
    fn push(&mut self, event: &Event) {
        self.records += 1;
        self.id_differences += u64::from(event.system_id != event.record_id);
        let created = event.created.to_rfc3339_opts(SecondsFormat::AutoSi, true);
        // Each digest field is a length-prefixed UTF-8 string in fixed order.
        // IDs and FILETIME remain exact decimal integers, including beyond 2^53.
        let fields = [
            ("offset", event.offset.to_string()),
            ("length", event.length.to_string()),
            ("recordId", event.record_id.to_string()),
            ("writtenFiletime", event.written_ticks.to_string()),
            ("eventId", event.event_id.to_string()),
            ("systemRecordId", event.system_id.to_string()),
            ("createdUtc", created),
            ("provider", event.provider.clone()),
            ("channel", event.channel.clone()),
            ("computer", event.computer.clone()),
        ];
        for (key, value) in fields {
            self.digest.update((value.len() as u64).to_le_bytes());
            self.digest.update(value.as_bytes());
            if self.records <= SAMPLE {
                let value = if value.chars().count() > 320 {
                    format!(
                        "{}… [truncated]",
                        value.chars().take(320).collect::<String>()
                    )
                } else {
                    value
                };
                self.metadata
                    .insert(format!("evtx.sample{}.{}", self.records, key), value);
            }
        }
    }
}

fn parse_chunk(
    data: Vec<u8>,
    base: u64,
    settings: &Arc<ParserSettings>,
    summary: &mut Summary,
    visit: &mut impl FnMut(&Event),
) -> Result<(), String> {
    let mut page = EvtxChunkData::new(data, true)
        .map_err(|_| format!("Invalid EVTX chunk or CRC at {base}"))?;
    let h = page.header.clone();
    if h.header_size != 128 || h.flags.contains(ChunkFlags::NO_CRC32) {
        return Err(format!("Unsupported or unchecked EVTX chunk at {base}"));
    }
    summary.chunks += 1;
    summary.dirty_chunks += u64::from(h.flags.contains(ChunkFlags::DIRTY));
    let end = h.free_space_offset as usize;
    if end == 512
        && h.last_event_record_data_offset == 0
        && h.first_event_record_id == u64::MAX
        && h.last_event_record_id == u64::MAX
    {
        return Ok(());
    }
    let mut chunk = page
        .parse(settings.clone())
        .map_err(|_| format!("Invalid chunk at {base}"))?;
    let bytes = chunk.data;
    let mut iter = chunk.iter();
    let mut pos = 512;
    let mut last = 0;
    let mut count = 0;
    while pos < end {
        let rest = &bytes[pos..end];
        if rest.len() < 32 || rest[..4] != [0x2a, 0x2a, 0, 0] {
            return Err(format!("Invalid record at {}", base + pos as u64));
        }
        let len = u32::from_le_bytes(rest[4..8].try_into().unwrap()) as usize;
        if len < 32
            || len > rest.len()
            || !len.is_multiple_of(8)
            || rest[len - 4..len] != rest[4..8]
        {
            return Err(format!("Invalid record length at {}", base + pos as u64));
        }
        let rec = iter
            .next()
            .and_then(Result::ok)
            .ok_or_else(|| format!("Undecodable event at {}", base + pos as u64))?;
        if rec.recovered
            || rec.binxml_offset != pos as u64 + 24
            || h.first_event_record_id.checked_add(count) != Some(rec.event_record_id)
        {
            return Err(format!("Inconsistent event at {}", base + pos as u64));
        }
        let event = decode(rec, base + pos as u64, len)?;
        summary.push(&event);
        visit(&event);
        count += 1;
        last = pos;
        pos += len;
    }
    if count == 0
        || iter.next().is_some()
        || last != h.last_event_record_data_offset as usize
        || h.last_event_record_number
            .checked_sub(h.first_event_record_number)
            != Some(count - 1)
        || h.last_event_record_id.checked_sub(h.first_event_record_id) != Some(count - 1)
    {
        return Err(format!("Record range mismatch in chunk at {base}"));
    }
    summary
        .ranges
        .push((h.first_event_record_id, h.last_event_record_id));
    Ok(())
}

pub fn scan(
    size: u64,
    mut read: impl FnMut(u64, usize) -> Result<Vec<u8>, String>,
    mut visit: impl FnMut(&Event),
) -> Result<Metadata, String> {
    if size > MAX_BYTES {
        return Ok(Metadata::from([
            ("evtx.status".into(), "oversized".into()),
            ("evtx.limitBytes".into(), MAX_BYTES.to_string()),
        ]));
    }
    if size < HEADER as u64 || !(size - HEADER as u64).is_multiple_of(CHUNK as u64) {
        return Err("Truncated EVTX source".into());
    }
    let header = read(0, HEADER)?;
    let h = EvtxFileHeader::from_bytes(&header).map_err(|_| "Invalid EVTX header")?;
    if header.len() != HEADER
        || h.header_block_size != HEADER as u16
        || h.header_size != 128
        || h.major_version != 3
        || !matches!(h.minor_version, 1 | 2)
        || h.flags.contains(HeaderFlags::NO_CRC32)
        || !h.validate_checksum()
    {
        return Err("Invalid or unsupported EVTX header or CRC".into());
    }
    let mut source_hash = Sha256::new();
    source_hash.update(&header);
    let mut s = Summary::default();
    let settings = Arc::new(
        ParserSettings::new()
            .validate_checksums(true)
            .recover_records(false)
            .separate_json_attributes(true)
            .indent(false),
    );
    for base in (HEADER as u64..size).step_by(CHUNK) {
        let data = read(base, CHUNK)?;
        if data.len() != CHUNK {
            return Err(format!("Short EVTX chunk read at {base}"));
        }
        source_hash.update(&data);
        if data.iter().all(|b| *b == 0) {
            continue;
        }
        parse_chunk(data, base, &settings, &mut s, &mut visit)?;
    }
    // A valid empty log has a checksummed empty chunk. Padding alone cannot
    // establish an empty event inventory.
    if s.chunks == 0 {
        return Err("No initialized EVTX chunks".into());
    }
    s.ranges.sort_unstable();
    if s.ranges.windows(2).any(|pair| pair[0].1 >= pair[1].0) {
        return Err("Overlapping EVTX record IDs".into());
    }
    let mut issues = vec![];
    if h.flags.contains(HeaderFlags::DIRTY) {
        issues.push("dirty file header");
    } else if s
        .ranges
        .last()
        .map_or(Some(1), |last| last.1.checked_add(1))
        != Some(h.next_record_id)
    {
        issues.push("next record ID disagrees with physical records");
    }
    if s.dirty_chunks > 0 {
        issues.push("dirty chunk flags");
    }
    if s.chunks != u64::from(h.chunk_count)
        || h.last_chunk_number
            .checked_sub(h.first_chunk_number)
            .and_then(|n| n.checked_add(1))
            != Some(s.chunks)
    {
        issues.push("declared chunk range differs from physical layout");
    }
    if s.id_differences > 0 {
        issues.push("record header and System IDs differ");
    }
    if s.ranges
        .windows(2)
        .any(|pair| pair[0].1.checked_add(1) != Some(pair[1].0))
    {
        issues.push("record ID gaps");
    }
    let status = if issues.is_empty() {
        "parsed"
    } else {
        "partial"
    };
    if !issues.is_empty() {
        s.metadata.insert("evtx.reason".into(), issues.join(", "));
    }
    for (key, value) in [
        ("status", status.to_owned()),
        (
            "scope",
            "Physical EVTX records, no carving. First three samples in file order.".into(),
        ),
        ("recordCount", s.records.to_string()),
        ("sampleCount", s.records.min(SAMPLE).to_string()),
        ("idDifferences", s.id_differences.to_string()),
        ("dirtyChunkCount", s.dirty_chunks.to_string()),
        ("chunkCount", s.chunks.to_string()),
        ("declaredChunks", h.chunk_count.to_string()),
        ("fileFlags", h.flags.bits().to_string()),
        ("sourceSha256", hex::encode(source_hash.finalize())),
        ("systemFieldsSha256", hex::encode(s.digest.finalize())),
    ] {
        s.metadata.insert(format!("evtx.{key}"), value);
    }
    Ok(s.metadata)
}

#[cfg(all(test, feature = "mod-viewers"))]
pub(crate) use tests::fixture;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
