//! A separate, bounded review pass over the original source. The text index
//! intentionally remains file-level. Stable IDs come from NIDs or MIME offsets.
use super::{
    normalize, Output, RangeReader, BODY, HTML, MAX_FOLDERS, MAX_MESSAGES, MAX_STREAM_TEXT_BYTES,
    MAX_TEXT, SUBJECT,
};
use serde::Serialize;

pub(super) const MAX_ATTACHMENTS: usize = 32;
pub(super) const PREVIEW_BYTES: usize = 8192;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailExamination {
    pub(super) folders: Vec<Folder>,
    pub(super) messages: Vec<Message>,
    pub(super) skipped: usize,
    pub(super) truncated: bool,
    #[serde(skip)]
    bytes: usize,
}

#[derive(Serialize)]
pub(super) struct Folder {
    pub id: u32,
    pub parent: Option<u32>,
    pub name: String,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Message {
    pub id: String,
    pub folder: Option<u32>,
    pub subject: String,
    pub sender: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub sent: Option<String>,
    pub received: Option<String>,
    pub body: String,
    pub attachments: Vec<Attachment>,
    pub incomplete_attachments: bool,
    pub truncated: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Attachment {
    pub name: String,
    pub mime: String,
    pub size: Option<u64>,
    pub preview: Option<String>,
}

pub(super) fn clip(s: &str, limit: usize) -> String {
    let s = s.trim_matches('\0').trim();
    s[..s.floor_char_boundary(limit.min(s.len()))].replace('\0', " ")
}

impl Attachment {
    // No external handlers, active content, writes or path-based extraction.
    pub fn set_preview(&mut self, data: &[u8]) {
        if data.len() > PREVIEW_BYTES || data.contains(&0) {
            return;
        }
        let suffix = self
            .name
            .trim_matches('\0')
            .rsplit_once('.')
            .map(|(_, s)| s.to_ascii_lowercase());
        if self
            .mime
            .trim_matches('\0')
            .eq_ignore_ascii_case("text/plain")
            || matches!(
                suffix.as_deref(),
                Some("txt" | "csv" | "log" | "json" | "md" | "xml" | "tsv")
            )
        {
            self.preview = std::str::from_utf8(data).ok().map(str::to_owned);
        }
    }
}

pub(super) fn filetime(time: i64) -> Option<String> {
    if time <= 0 {
        return None;
    }
    let ticks = time.checked_sub(116_444_736_000_000_000)?;
    let dt = chrono::DateTime::from_timestamp(
        ticks.div_euclid(10_000_000),
        (ticks.rem_euclid(10_000_000) * 100) as u32,
    )?;
    Some(dt.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
}

impl Message {
    // DisplayTo/Cc/Bcc often contain only a local alias. Keep those values
    // and add SMTP addresses from the recipient records for filtering.
    pub fn recipient(&mut self, kind: u32, name: Option<&str>, raw: &str) {
        let field = match kind {
            1 => &mut self.to,
            2 => &mut self.cc,
            3 => &mut self.bcc,
            _ => return,
        };
        let address = raw.trim_matches('\0').trim();
        if !address.contains('@')
            || field.len() >= 2048
            || address.len() > 512
            || field
                .to_ascii_lowercase()
                .contains(&address.to_ascii_lowercase())
        {
            return;
        }
        if !field.is_empty()
            && name.is_some_and(|s| field.eq_ignore_ascii_case(s.trim_matches('\0').trim()))
        {
            field.push_str(&format!(" <{address}>"));
            return;
        }
        if !field.is_empty() {
            field.push_str(", ");
        }
        field.push_str(address);
    }

    pub fn mapi(
        id: u32,
        folder: Option<u32>,
        mut field: impl FnMut(u16) -> Option<String>,
    ) -> Self {
        let mut get = |tag| normalize(tag, &field(tag)?).map(|s| s.into_owned());
        let name = get(0x0c1a).unwrap_or_default();
        let address = get(0x5d01)
            .or_else(|| get(0x0c1f))
            .or_else(|| get(0x0065))
            .unwrap_or_default();
        let sender = if name.is_empty() {
            address
        } else if address.is_empty() || name == address {
            name
        } else {
            format!("{name} <{address}>")
        };
        let body = get(BODY).or_else(|| get(HTML)).unwrap_or_default();
        Self {
            id: format!("mapi-{id:08x}"),
            folder,
            sender,
            body,
            subject: get(SUBJECT).unwrap_or_default(),
            to: get(0x0e04).unwrap_or_default(),
            cc: get(0x0e03).unwrap_or_default(),
            bcc: get(0x0e02).unwrap_or_default(),
            ..Default::default()
        }
    }
}

impl MailExamination {
    pub(super) fn full(&self) -> bool {
        self.messages.len() >= MAX_MESSAGES || self.bytes >= MAX_RESPONSE
    }

    pub(super) fn folder(&mut self, id: u32, parent: Option<u32>, name: String) {
        if self.folders.len() >= MAX_FOLDERS {
            self.truncated = true;
            return;
        }
        let parent = parent.filter(|&p| p != id);
        let name = clip(&name, 512);
        self.folders.push(Folder {
            id,
            parent,
            name: if name.is_empty() && parent.is_none() {
                "Store root".into()
            } else {
                name
            },
        });
    }

    pub(super) fn push(&mut self, mut message: Message) {
        for value in [
            &mut message.subject,
            &mut message.sender,
            &mut message.to,
            &mut message.cc,
            &mut message.bcc,
        ] {
            message.truncated |= value.len() > 2048;
            *value = clip(value, 2048);
        }
        message.truncated |= message.body.len() >= MAX_TEXT;
        message.body = clip(&message.body, MAX_TEXT);
        for att in &mut message.attachments {
            att.name = clip(&att.name, 512);
            att.mime = clip(&att.mime, 128);
        }
        let size = serde_json::to_vec(&message).map_or(MAX_RESPONSE + 1, |s| s.len());
        if self.full() || self.bytes + size > MAX_RESPONSE {
            self.bytes = MAX_RESPONSE;
            self.truncated = true;
            return;
        }
        self.bytes += size;
        self.messages.push(message);
    }
}

// Decode one bounded MIME message at a time. Skip the remainder of an
// oversized message, but continue looking for later mbox envelope lines.
// Fixed-size line fragments prevent unbounded allocations on binary data.
const MAX_MIME: usize = 10 * 1024 * 1024;
pub(super) fn mime(
    mut reader: RangeReader,
    mbox: bool,
    out: &mut Output<'_>,
) -> Result<(), &'static str> {
    use std::io::{BufRead, BufReader, Read};
    let len = reader.len;
    if !mbox {
        let data = reader
            .range(0, len.min(MAX_MIME as u64) as usize)
            .ok_or("failed")?;
        return mime_entry(&data, 0, len > MAX_MIME as u64, out)
            .then_some(())
            .ok_or("failed");
    }
    let mut reader = BufReader::with_capacity(64 * 1024, reader);
    let mut fragment = Vec::new();
    let mut message = Vec::new();
    let mut continued = false;
    let mut envelope = false;
    let mut offset = 0u64;
    let mut start = 0;
    let mut records = 0;
    let mut parsed = false;
    while offset < len {
        fragment.clear();
        // read_until can span a cache boundary, so "From " need not fit
        // in one evidence read. Only a line's first fragment can be a marker.
        let n = reader
            .by_ref()
            .take(64 * 1024)
            .read_until(b'\n', &mut fragment)
            .map_err(|_| "failed")?;
        if n == 0 {
            return Err("failed");
        }
        if !continued {
            envelope = fragment.starts_with(b"From ");
            if envelope && !message.is_empty() {
                parsed |= mime_entry(&message, start, offset - start > MAX_MIME as u64, out);
                message.clear();
                records += 1;
                if out.full() || records >= MAX_MESSAGES {
                    out.truncate();
                    break;
                }
            }
        }
        offset += n as u64;
        continued = !fragment.ends_with(b"\n");
        if envelope {
            start = offset;
        } else {
            message.extend_from_slice(&fragment[..n.min(MAX_MIME - message.len())]);
        }
    }
    if !message.is_empty() {
        parsed |= mime_entry(&message, start, offset - start > MAX_MIME as u64, out);
    }
    parsed.then_some(()).ok_or("failed")
}

fn addresses<'a>(value: Option<&'a mail_parser::Address<'a>>) -> String {
    let mut text = String::new();
    if let Some(list) = value {
        for address in list.iter().take(128) {
            let name = address.name().unwrap_or_default();
            let email = address.address().unwrap_or_default();
            if !text.is_empty() {
                text.push_str(", ");
            }
            if !name.is_empty() {
                text.push_str(name);
            }
            if !email.is_empty() {
                if name.is_empty() {
                    text.push_str(email);
                } else {
                    text.push_str(&format!(" <{email}>"));
                }
            }
            if text.len() >= 2048 {
                break;
            }
        }
    }
    text
}

fn mime_entry(data: &[u8], offset: u64, clipped: bool, out: &mut Output<'_>) -> bool {
    use mail_parser::MimeHeaders;
    let Some(m) = mail_parser::MessageParser::default().parse(data) else {
        out.skipped();
        return false;
    };
    let mut message = Message {
        id: format!("mime-{offset:x}"),
        subject: m.subject().unwrap_or_default().into(),
        sender: addresses(m.from()),
        to: addresses(m.to()),
        cc: addresses(m.cc()),
        bcc: addresses(m.bcc()),
        sent: m.date().map(|d| d.to_rfc3339()),
        truncated: clipped,
        incomplete_attachments: clipped || m.attachment_count() > MAX_ATTACHMENTS,
        ..Default::default()
    };
    for i in 0..m.text_body_count().max(1) {
        if let Some(body) = m.body_text(i) {
            if !message.body.is_empty() {
                message.body.push('\n');
            }
            let limit = body.len().min(MAX_TEXT - message.body.len());
            message.truncated |= limit < body.len();
            message
                .body
                .push_str(&body[..body.floor_char_boundary(limit)]);
            if message.body.len() >= MAX_TEXT {
                break;
            }
        }
    }
    if clipped {
        out.truncate();
    }
    let view = match out {
        Output::View(view) => view,
        Output::Index(text) => {
            for field in [
                &message.subject,
                &message.sender,
                &message.to,
                &message.cc,
                &message.bcc,
                &message.body,
            ] {
                let room = MAX_STREAM_TEXT_BYTES - text.len();
                if room == 0 {
                    break;
                }
                let limit = field.len().min(room).min(MAX_TEXT);
                if limit > 0 {
                    text.push_str(&field[..field.floor_char_boundary(limit)]);
                    if text.len() < MAX_STREAM_TEXT_BYTES {
                        text.push('\n');
                    }
                }
            }
            return true;
        }
    };
    // A clipped MIME part has no reliable length or attachment preview.
    for part in m
        .attachments()
        .take(if clipped { 0 } else { MAX_ATTACHMENTS })
    {
        let mut att = Attachment {
            name: part.attachment_name().unwrap_or_default().into(),
            mime: part
                .content_type()
                .map(|ct| format!("{}/{}", ct.ctype(), ct.subtype().unwrap_or_default()))
                .unwrap_or_default(),
            size: Some(part.contents().len() as u64),
            preview: None,
        };
        att.set_preview(part.contents());
        message.attachments.push(att);
    }
    view.push(message);
    true
}
