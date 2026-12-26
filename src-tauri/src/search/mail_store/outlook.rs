//! Compound Outlook message streams and Unicode v23 PST traversal.
use super::{
    append_message, decode,
    examination::{filetime, Attachment, MAX_ATTACHMENTS, PREVIEW_BYTES},
    Message, Output, HTML, MAX_FOLDERS, MAX_MESSAGES, MAX_TEXT, TAGS,
};
use outlook_pst::{ltp::prop_context::PropertyValue, messaging::message::UnicodeMessage};
use std::{
    collections::{HashSet, VecDeque},
    io::{Cursor, Read},
    rc::Rc,
};

type Compound = cfb::CompoundFile<Cursor<Vec<u8>>>;

fn stream(file: &mut Compound, name: &str, limit: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    file.open_stream(name)
        .ok()?
        .take(limit as u64)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}

fn msg_field(file: &mut Compound, root: &str, id: u16) -> Option<String> {
    for kind in [0x1f, 0x1e, 0x102] {
        if kind == 0x102 && id != HTML {
            continue;
        }
        let name = format!("{root}/__substg1.0_{id:04X}{kind:04X}");
        if let Some(bytes) = stream(file, &name, MAX_TEXT) {
            return decode(kind, &bytes);
        }
    }
    None
}

pub(super) fn msg(data: Vec<u8>, out: &mut Output<'_>) -> Option<()> {
    let mut file = cfb::CompoundFile::open(Cursor::new(data)).ok()?;
    if !file.is_stream("/__properties_version1.0") {
        return None;
    }
    let field = |id| msg_field(&mut file, "", id);
    match out {
        Output::Index(text) => append_message(text, field),
        Output::View(view) => {
            let mut message = Message::mapi(0, None, field);
            message.truncated = file.read_root_storage().any(|e| {
                e.is_stream()
                    && (e.name().starts_with("__substg1.0_1000")
                        || e.name().starts_with("__substg1.0_1013"))
                    && e.len() > MAX_TEXT as u64
            });
            // Top-level MSG properties have a 32-byte header and fixed
            // property records. Time fields are inline FILETIME values.
            if let Some(props) = stream(&mut file, "/__properties_version1.0", 64 * 1024) {
                for item in props.get(32..).unwrap_or_default().as_chunks::<16>().0 {
                    let date = || filetime(i64::from_le_bytes(item[8..16].try_into().ok()?));
                    match &item[..4] {
                        [0x40, 0, 0x39, 0] => message.sent = date(),
                        [0x40, 0, 6, 0x0e] => message.received = date(),
                        _ => (),
                    }
                }
            }
            let recipient_dirs: Vec<_> = file
                .read_root_storage()
                .filter(|e| e.is_storage() && e.name().starts_with("__recip_version1.0_#"))
                .take(128)
                .map(|e| format!("/{}", e.name()))
                .collect();
            for dir in recipient_dirs {
                let Some(props) =
                    stream(&mut file, &format!("{dir}/__properties_version1.0"), 8192)
                else {
                    continue;
                };
                let Some(role) = props
                    .get(8..)
                    .unwrap_or_default()
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .find(|col| col[..4] == [3, 0, 0x15, 0x0c])
                    .and_then(|col| Some(u32::from_le_bytes(col[8..12].try_into().ok()?)))
                else {
                    continue;
                };
                if let Some(address) = msg_field(&mut file, &dir, 0x39fe)
                    .or_else(|| msg_field(&mut file, &dir, 0x3003))
                {
                    let name = msg_field(&mut file, &dir, 0x3001);
                    message.recipient(role, name.as_deref(), &address);
                }
            }
            let dirs: Vec<_> = file
                .read_root_storage()
                .filter(|e| e.is_storage() && e.name().starts_with("__attach_version1.0_#"))
                .take(MAX_ATTACHMENTS + 1)
                .map(|e| format!("/{}", e.name()))
                .collect();
            message.incomplete_attachments = dirs.len() > MAX_ATTACHMENTS;
            for root in dirs.iter().take(MAX_ATTACHMENTS) {
                let mut att = Attachment {
                    name: [0x3707, 0x3704, 0x3001]
                        .iter()
                        .find_map(|&id| msg_field(&mut file, root, id))
                        .unwrap_or_default(),
                    mime: msg_field(&mut file, root, 0x370e).unwrap_or_default(),
                    ..Default::default()
                };
                let path = format!("{root}/__substg1.0_37010102");
                if let Ok(entry) = file.entry(&path) {
                    att.size = Some(entry.len());
                    if entry.len() <= PREVIEW_BYTES as u64 {
                        if let Some(bytes) = stream(&mut file, &path, PREVIEW_BYTES) {
                            att.set_preview(&bytes);
                        }
                    }
                }
                message.attachments.push(att);
            }
            view.push(message);
        }
    }
    Some(())
}

fn value(id: u16, property: &PropertyValue) -> Option<String> {
    match property {
        PropertyValue::Unicode(v) => Some(String::from_utf16_lossy(
            &v.buffer()[..v.buffer().len().min(MAX_TEXT)],
        )),
        PropertyValue::String8(v) => decode(0x1e, v.buffer()),
        PropertyValue::Binary(v) if id == HTML => decode(0x102, v.buffer()),
        _ => None,
    }
}

fn pst_details(message: &UnicodeMessage, record: &mut Message) {
    let date = |id| match message.properties().get(id)? {
        PropertyValue::Time(v) => filetime(*v),
        _ => None,
    };
    record.sent = date(0x39);
    record.received = date(0x0e06);
    let recipients = message.recipient_table();
    let ctx = recipients.context();
    for row in recipients.rows_matrix().take(128) {
        let Ok(cols) = row.columns(ctx) else {
            continue;
        };
        let field = |id| {
            let (i, col) = ctx
                .columns()
                .iter()
                .enumerate()
                .find(|(_, col)| col.prop_id() == id)?;
            message
                .store()
                .read_table_column(recipients, cols.get(i)?.as_ref()?, col.prop_type())
                .ok()
        };
        if let Some(PropertyValue::Integer32(role)) = field(0x0c15) {
            if let Some(address) = [0x39fe, 0x3003]
                .iter()
                .find_map(|&id| value(id, &field(id)?))
            {
                let name = field(0x3001).and_then(|v| value(0x3001, &v));
                record.recipient(role as u32, name.as_deref(), &address);
            }
        }
    }
    let Some(table) = message.attachment_table() else {
        record.incomplete_attachments = matches!(
            message.properties().get(0x0e1b),
            Some(PropertyValue::Boolean(true))
        );
        return;
    };
    let ctx = table.context();
    for row in table.rows_matrix().take(MAX_ATTACHMENTS + 1) {
        if record.attachments.len() == MAX_ATTACHMENTS {
            record.incomplete_attachments = true;
            break;
        }
        let Ok(cols) = row.columns(ctx) else {
            record.incomplete_attachments = true;
            continue;
        };
        let mut att = Attachment::default();
        for (i, col) in ctx.columns().iter().enumerate() {
            let id = col.prop_id();
            if !matches!(id, 0x3704 | 0x3707 | 0x3001 | 0x370e | 0x0e20) {
                continue;
            }
            let Some(Some(cell)) = cols.get(i) else {
                continue;
            };
            let Ok(prop) = message
                .store()
                .read_table_column(table, cell, col.prop_type())
            else {
                continue;
            };
            match id {
                0x0e20 => {
                    if let PropertyValue::Integer32(size) = prop {
                        att.size = u64::try_from(size).ok();
                    }
                }
                0x370e => att.mime = value(id, &prop).unwrap_or_default(),
                _ if id == 0x3707 || att.name.is_empty() => {
                    att.name = value(id, &prop).unwrap_or_default()
                }
                _ => (),
            }
        }
        record.attachments.push(att);
    }
}

pub(super) fn pst(data: Vec<u8>, out: &mut Output<'_>) -> Option<()> {
    use outlook_pst::{
        messaging::{folder::UnicodeFolder, store::UnicodeStore},
        UnicodePstFile,
    };
    let pst = UnicodePstFile::read_from(Box::new(Cursor::new(data))).ok()?;
    let store = UnicodeStore::read(Rc::new(pst)).ok()?;
    let root = store.properties().ipm_sub_tree_entry_id().ok()?;
    let mut visited = HashSet::from([u32::from(root.node_id())]);
    let mut queue = VecDeque::from([(root, None)]);
    let mut remaining = MAX_MESSAGES;
    let mut folder_budget = MAX_FOLDERS - 1;
    let mut failed = false;
    let mut tags = TAGS.to_vec();
    if matches!(out, Output::View(_)) {
        tags.extend([0x0039, 0x0e06, 0x0e1b]);
    }
    while let Some((entry, parent)) = queue.pop_front() {
        let Ok(folder) = UnicodeFolder::read(store.clone(), &entry) else {
            failed = true;
            out.truncate();
            continue;
        };
        let folder_id = u32::from(entry.node_id());
        if let Output::View(view) = out {
            let name = folder
                .properties()
                .display_name()
                .map(|s| s.to_string())
                .unwrap_or_default();
            view.folder(folder_id, parent, name);
        }
        if let Some(table) = folder.contents_table() {
            for row in table.rows_matrix().take(remaining) {
                remaining -= 1;
                let node: u32 = row.id().into();
                let id = store.properties().make_entry_id(node.into()).ok()?;
                let Ok(message) = UnicodeMessage::read(store.clone(), &id, Some(&tags)) else {
                    failed = true;
                    out.skipped();
                    continue;
                };
                let field = |id| value(id, message.properties().get(id)?);
                match out {
                    Output::Index(text) => append_message(text, field),
                    Output::View(view) => {
                        let mut record = Message::mapi(node, Some(folder_id), field);
                        pst_details(&message, &mut record);
                        view.push(record);
                    }
                }
                if out.full() {
                    out.truncate();
                    return Some(());
                }
            }
        }
        if remaining == 0 {
            out.truncate();
            break;
        }
        if let Some(table) = folder.hierarchy_table() {
            for row in table.rows_matrix().take(folder_budget) {
                folder_budget -= 1;
                let id: u32 = row.id().into();
                if visited.insert(id) {
                    queue.push_back((
                        store.properties().make_entry_id(id.into()).ok()?,
                        Some(folder_id),
                    ));
                }
            }
            if folder_budget == 0 {
                out.truncate();
            }
        }
    }
    (!failed).then_some(())
}
