//! A fresh, bounded read of the selected evidence entry, independent of
//! the search index. IDs identify records within this entry, not a row number
//! in a filtered/sorted table. Times stay UTC strings to preserve sub-ms ticks.
use super::{browser, prefetch_parts, prefetch_paths, shortcuts, wide, word, Parsed, FAILED};
use chrono::{DateTime, Datelike, SecondsFormat, Utc};
use serde::Serialize;

mod history;
mod links;

const MAX_ROWS: usize = 4_096;
const MAX_FIELDS: usize = 72;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;
const MAX_VALUE: usize = 4096;

#[derive(Debug, Serialize)]
pub struct ArtifactView {
    format: &'static str,
    records: Vec<Record>,
    notes: Vec<&'static str>,
    skipped: usize,
    truncated: bool,
    #[serde(skip)]
    used: usize,
}

#[derive(Clone, Debug, Serialize)]
struct Record {
    id: String,
    title: String,
    summary: String,
    fields: Vec<(String, String)>,
    times: Vec<(&'static str, String)>,
    truncated: bool,
}

impl ArtifactView {
    fn new(format: &'static str, scope: &'static str) -> Self {
        Self {
            format,
            records: vec![],
            notes: vec![scope],
            skipped: 0,
            truncated: false,
            used: 0,
        }
    }

    fn push(&mut self, row: Record) -> bool {
        let bytes = serde_json::to_vec(&row).map_or(MAX_RESPONSE, |bytes| bytes.len());
        if self.records.len() >= MAX_ROWS || self.used + bytes > MAX_RESPONSE {
            self.truncated = true;
            return false;
        }
        self.used += bytes;
        self.records.push(row);
        true
    }
}

fn bound(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.into()
    } else {
        format!("{}…", &s[..s.floor_char_boundary(max)])
    }
}

impl Record {
    fn new(id: String, title: &str, summary: &str) -> Self {
        Self {
            id,
            title: bound(title, 512),
            summary: bound(summary, 1024),
            fields: vec![],
            times: vec![],
            truncated: false,
        }
    }

    fn field(&mut self, label: &str, value: &str) {
        if self.fields.len() >= MAX_FIELDS {
            self.truncated = true;
            return;
        }
        if !value.trim().is_empty() {
            self.truncated |= label.len() > 160 || value.len() > MAX_VALUE;
            self.fields
                .push((bound(label, 160), bound(value, MAX_VALUE)));
        }
    }

    fn time(&mut self, label: &'static str, stamp: Option<DateTime<Utc>>) {
        if let Some(date) = stamp.filter(|t| (1601..=9999).contains(&t.year())) {
            self.times
                .push((label, date.to_rfc3339_opts(SecondsFormat::Nanos, true)));
        }
    }
}

// Windows FILETIME counts 100 ns ticks from 1601. A zero field is unset.
fn filetime(ticks: u64) -> Option<DateTime<Utc>> {
    if ticks == 0 {
        return None;
    }
    DateTime::from_timestamp(
        (ticks / 10_000_000) as i64 - 11_644_473_600,
        (ticks % 10_000_000) as u32 * 100,
    )
}
fn date_at(data: &[u8], offset: usize) -> Option<DateTime<Utc>> {
    filetime(u64::from_le_bytes(*data.get(offset..)?.first_chunk()?))
}

pub(super) fn parse(path: &str, data: &[u8]) -> Result<ArtifactView, String> {
    let leaf = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    let ext = leaf.rsplit_once('.').map_or("", |(_, ext)| ext);
    let parsed = std::panic::catch_unwind(|| match ext {
        "evtx" => events(data),
        "pf" if data.starts_with(b"MAM") => Err("compressed"),
        "pf" => prefetch(data),
        "lnk" => links::single(data),
        "automaticdestinations-ms" => links::automatic(data),
        "customdestinations-ms" => links::custom(data),
        _ if super::supports(&leaf, ext) => history::read(data),
        _ => Err("unsupported"),
    })
    .unwrap_or(Err(FAILED));
    parsed.map_err(|why| {
        match why {
            "compressed" => "Compressed Prefetch is not supported. Review the original file.",
            "unsupported" if matches!(ext, "" | "db" | "sqlite" | "sqlite3") => {
                "No supported browser tables were found in this database."
            }
            "unsupported" => "This artifact format or version is not supported.",
            _ => "Could not decode this artifact. The data may be damaged or incomplete.",
        }
        .to_owned()
    })
}

fn prefetch(bytes: &[u8]) -> Parsed<ArtifactView> {
    // File information starts after the 84-byte SCCA header. The two v30
    // layouts have different run-count offsets but share the time array.
    let (data, table) = prefetch_parts(bytes)?;
    let version = word(data, 0)?;
    let metrics = word(data, 84)?;
    let (first, slots, count) = match version {
        17 => (120, 1, Some(144)),
        23 => (128, 1, Some(152)),
        26 => (128, 8, Some(208)),
        30 if metrics == 304 => (128, 8, Some(208)),
        30 | 31 if metrics == 296 => (128, 8, Some(200)),
        30 | 31 => (128, 8, None),
        _ => return Err("unsupported"),
    };
    if word(data, 100)? < first + slots * 8 {
        return Err(FAILED);
    }
    let name = wide(&data[16..76]);
    let mut view=ArtifactView::new("Windows Prefetch","Run times come from the Prefetch header. Referenced files have no independent run time and do not identify a user.");
    for slot in 0..slots {
        let time = date_at(data, first + slot * 8);
        if time.is_none() && slot != 0 {
            continue;
        }
        let mut row = Record::new(
            format!("pf-run-{slot}"),
            if name.is_empty() {
                "Prefetch record"
            } else {
                &name
            },
            if slot == 0 {
                "Most recent run slot"
            } else {
                "Earlier run slot"
            },
        );
        row.field("Executable", &name);
        row.field("Format version", &version.to_string());
        row.field("Prefetch hash", &format!("{:08X}", word(data, 76)?));
        row.field("Time slot", &(slot + 1).to_string());
        if let Some(offset) = count.filter(|c| c + 4 <= word(data, 100).unwrap_or_default()) {
            row.field("Recorded run count", &word(data, offset)?.to_string());
        }
        row.time("Recorded run", time);
        view.push(row);
    }
    for (index, raw) in prefetch_paths(table).enumerate() {
        let path = wide(&raw[..raw.len().min(2 * MAX_VALUE)]);
        let leaf = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        let mut row = Record::new(format!("pf-reference-{index}"), leaf, "Referenced path");
        row.field("Path", &path);
        row.field("Referenced by", &name);
        row.truncated |= raw.len() > 2 * MAX_VALUE;
        if !view.push(row) {
            break;
        }
    }
    Ok(view)
}

fn events(data: &[u8]) -> Parsed<ArtifactView> {
    use evtx::{EvtxFileHeader, EvtxParser, HeaderFlags, ParserSettings};
    use serde_json::Value;
    fn scalar(value: &Value) -> String {
        match value {
            Value::String(s) => bound(s, MAX_VALUE),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => String::new(),
        }
    }
    fn flatten(row: &mut Record, key: &str, value: &Value, depth: usize) {
        if depth >= 14 || row.fields.len() >= MAX_FIELDS {
            row.truncated = true;
            return;
        }
        match value {
            Value::Object(o) => {
                for (k, v) in o {
                    let name = bound(k, 160);
                    let label = if key.is_empty() {
                        name
                    } else {
                        format!("{key}.{name}")
                    };
                    flatten(row, &label, v, depth + 1);
                    if row.fields.len() >= MAX_FIELDS {
                        row.truncated = true;
                        break;
                    }
                }
            }
            Value::Array(a) => {
                for (n, v) in a.iter().enumerate() {
                    flatten(row, &format!("{key}[{n}]"), v, depth + 1);
                    if row.fields.len() >= MAX_FIELDS {
                        row.truncated = true;
                        break;
                    }
                }
            }
            Value::String(s) => row.field(key, s),
            _ => row.field(key, &scalar(value)),
        }
    }
    let mut view=ArtifactView::new("Windows event log","Event creation and the log record write are separate timestamps. Record IDs may differ for forwarded events.");
    let header = EvtxFileHeader::from_bytes(data).map_err(|_| FAILED)?;
    let declared = usize::from(header.chunk_count);
    let end = 4096 + declared * 65536;
    // EVTX preallocates space in whole chunks. After an orderly close, the
    // unused tail of a non-wrapped log can contain arbitrary bytes. Never
    // parse these as records or count them as failed events.
    let clean = header.validate_checksum() && !header.flags.contains(HeaderFlags::DIRTY);
    let data = if clean
        && header.first_chunk_number == 0
        && header.last_chunk_number.checked_add(1) == Some(declared as u64)
        && header.header_block_size == 4096
        && end < data.len()
        && data[4096..end]
            .as_chunks::<65536>()
            .0
            .iter()
            .all(|chunk| chunk.starts_with(b"ElfChnk\0"))
    {
        view.notes
            .push("Unused space after the declared event chunks was excluded.");
        &data[..end]
    } else {
        if !clean || end > data.len() {
            view.notes.push("The log header is dirty, inconsistent or incomplete. Treat the displayed records as a partial sample.");
        }
        data
    };
    let settings = ParserSettings::default()
        .validate_checksums(true)
        .recover_records(false)
        .separate_json_attributes(true);
    let mut parser = EvtxParser::from_read_seek(std::io::Cursor::new(data))
        .map_err(|_| FAILED)?
        .with_configuration(settings);
    for (n, record) in parser.records_json_value().enumerate() {
        if n >= MAX_ROWS {
            view.truncated = true;
            break;
        }
        let Ok(record) = record else {
            view.skipped += 1;
            continue;
        };
        let ev = &record.data["Event"];
        let sys = &ev["System"];
        let provider = scalar(&sys["Provider_attributes"]["Name"]);
        let event = scalar(&sys["EventID"]);
        let computer = scalar(&sys["Computer"]);
        let mut row = Record::new(
            format!("evtx-{}-{n}", record.event_record_id),
            &format!(
                "Event {} · {}",
                if event.is_empty() { "unknown" } else { &event },
                provider
            ),
            &format!("Record {} · {computer}", record.event_record_id),
        );
        row.field("Log record ID", &record.event_record_id.to_string());
        row.field("Event ID", &event);
        row.field("Provider", &provider);
        row.field("Computer", &computer);
        row.field("Channel", &scalar(&sys["Channel"]));
        let created = sys["TimeCreated_attributes"]["SystemTime"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.to_utc());
        row.time("Event created", created);
        row.time("Record written", filetime(record.filetime.0));
        if let Some(fields) = ev.as_object() {
            for (key, val) in fields.iter().filter(|(k, _)| k.as_str() != "System") {
                flatten(&mut row, key, val, 0);
            }
        }
        flatten(&mut row, "System", sys, 0);
        if !view.push(row) {
            break;
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests;
