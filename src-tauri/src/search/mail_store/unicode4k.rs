//! The Unicode 4K variant (version 36) is not handled by outlook-pst.
//! Follow only live node and block references. No scanning of slack or
//! string carving. Skip unsupported multi-block heaps and subnode indexes.

use super::{
    append_message, decode,
    examination::{filetime, Attachment, MAX_ATTACHMENTS, PREVIEW_BYTES},
    Message, Output, RangeReader, HTML, MAX_FOLDERS, MAX_MESSAGES, MAX_TEXT,
};
use std::{collections::HashSet, io::Read};

const PAGE: usize = 4096;
const NBT: u8 = 0x81;
const BBT: u8 = 0x80;

fn word(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..)?.get(..2)?.try_into().ok()?,
    ))
}
fn dword(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..)?.get(..4)?.try_into().ok()?,
    ))
}
fn qword(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        data.get(offset..)?.get(..8)?.try_into().ok()?,
    ))
}

fn crc(data: &[u8]) -> u32 {
    // MS-PST CRC uses a zero seed and no final complement.
    let mut hash = crc32fast::Hasher::new_with_initial(!0);
    hash.update(data);
    !hash.finalize()
}

// A BREF contains both a BID and an absolute 64-bit offset.
type BRef = (u64, u64);
fn reference(row: &[u8], offset: usize) -> Option<BRef> {
    Some((qword(row, offset)?, qword(row, offset + 8)?))
}

fn page(
    reader: &mut RangeReader,
    kind: u8,
    (bid, offset): BRef,
    expected: Option<u8>,
) -> Option<(Vec<u8>, u8)> {
    if offset % PAGE as u64 != 0 {
        return None;
    }
    let mut data = reader.range(offset, PAGE)?;
    if data[4072..4074] != [kind, kind]
        || qword(&data, 4080)? != bid
        || crc(&data[..4072]) != dword(&data, 4076)?
    {
        return None;
    }
    let count = word(&data, 4056)? as usize;
    let width = data[4060] as usize;
    let level = data[4061];
    let expected_width = if level == 0 && kind == NBT { 32 } else { 24 };
    if level > 8
        || expected.is_some_and(|d| level != d)
        || width != expected_width
        || count > word(&data, 4058)? as usize
        || count * width > 4056
    {
        return None;
    }
    data.truncate(count * width);
    Some((data, level))
}

fn walk_nodes(
    reader: &mut RangeReader,
    root: BRef,
    mut visit: impl FnMut(&[u8]) -> Option<bool>,
) -> Option<()> {
    let mut pending = vec![(root, None)];
    let mut seen = HashSet::new();
    while let Some((pointer, expected)) = pending.pop() {
        if seen.len() >= 4096 || !seen.insert(pointer.1) {
            return None;
        }
        let (data, level) = page(reader, NBT, pointer, expected)?;
        if level > 0 {
            for row in data.as_chunks::<24>().0.iter().rev() {
                pending.push((reference(row, 8)?, Some(level - 1)));
            }
        } else {
            for row in data.as_chunks::<32>().0 {
                if !visit(row)? {
                    return Some(());
                }
            }
        }
    }
    Some(())
}

struct Blocks {
    reader: RangeReader,
    root: BRef,
    remaining: usize,
}
impl Blocks {
    // Resolve only live block IDs. A large store's block tree can contain
    // millions of unrelated attachments. Never collect that tree in memory.
    fn lookup(&mut self, bid: u64) -> Option<(u64, usize, usize)> {
        let key = bid & !1;
        let mut pointer = self.root;
        let mut expected = None;
        loop {
            let (data, level) = page(&mut self.reader, BBT, pointer, expected)?;
            let mut selected = None;
            let mut previous = None;
            for row in data.as_chunks::<24>().0 {
                let lower = qword(row, 0)? & !1;
                if previous.is_some_and(|last| lower <= last) {
                    return None;
                }
                previous = Some(lower);
                if lower <= key {
                    selected = Some(row);
                }
            }
            let row = selected?;
            if level == 0 {
                if qword(row, 0)? & !1 != key {
                    return None;
                }
                return Some((
                    qword(row, 8)?,
                    word(row, 16)? as usize,
                    word(row, 18)? as usize,
                ));
            }
            pointer = reference(row, 8)?;
            expected = Some(level - 1);
        }
    }
    fn read(&mut self, bid: u64) -> Option<Vec<u8>> {
        let (offset, stored, expanded) = self.lookup(bid)?;
        if expanded > self.remaining {
            self.reader.state.limited.set(true);
            return None;
        }
        self.remaining -= expanded;
        if offset % 512 != 0 || stored == 0 || stored > expanded {
            return None;
        }
        let block = self
            .reader
            .range(offset, (stored + 24).div_ceil(512) * 512)?;
        let trailer = &block[block.len() - 24..];
        let bytes = &block[..stored];
        if word(trailer, 0)? as usize != stored
            || (qword(trailer, 8)? & !1) != (bid & !1)
            || word(trailer, 18)? as usize != expanded
            || crc(bytes) != dword(trailer, 4)?
        {
            return None;
        }
        if expanded == stored {
            return Some(bytes.to_vec());
        }
        let mut output = Vec::new();
        flate2::read::ZlibDecoder::new(bytes)
            .take(expanded as u64 + 1)
            .read_to_end(&mut output)
            .ok()?;
        (output.len() == expanded).then_some(output)
    }

    // A large external property (often HTML) can span a data tree. Stream
    // XBLOCK/XXBLOCK children in order, validating every block we use. The
    // declared total never determines allocation size.
    fn property(&mut self, bid: u64) -> Option<(Vec<u8>, bool)> {
        let data = self.read(bid)?;
        if bid & 2 == 0 {
            return Some((data, false));
        }
        let level = *data.get(1)?;
        let mut bytes = Vec::new();
        let mut remaining = 512;
        let clipped = self.append_tree(&data, level, &mut bytes, &mut remaining)?;
        Some((bytes, clipped))
    }

    fn append_tree(
        &mut self,
        data: &[u8],
        level: u8,
        bytes: &mut Vec<u8>,
        remaining: &mut usize,
    ) -> Option<bool> {
        if !matches!(level, 1 | 2) || data.get(..2)? != [1, level] {
            return None;
        }
        let count = word(data, 2)? as usize;
        let expected = dword(data, 4)? as usize;
        let start = bytes.len();
        if count == 0 || expected == 0 || data.len() != 8 + count * 8 {
            return None;
        }
        for child in data[8..].as_chunks::<8>().0 {
            let bid = qword(child, 0)?;
            if (bid & 2 != 0) != (level == 2) {
                return None;
            }
            if bytes.len() == MAX_TEXT || *remaining == 0 {
                return (bytes.len() - start < expected).then_some(true);
            }
            *remaining -= 1;
            let part = self.read(bid)?;
            if level == 2 {
                if self.append_tree(&part, 1, bytes, remaining)? {
                    return (bytes.len() - start < expected).then_some(true);
                }
            } else {
                if part.len() > expected.checked_sub(bytes.len() - start)? {
                    return None;
                }
                let n = part.len().min(MAX_TEXT - bytes.len());
                bytes.extend_from_slice(&part[..n]);
                if n < part.len() {
                    return Some(true);
                }
            }
        }
        (bytes.len() - start == expected).then_some(false)
    }
}

// Heap-on-node allocation table, single-page HIDs only.
fn heap(bytes: &[u8], hid: u32) -> Option<&[u8]> {
    if hid == 0 || hid & 31 != 0 || hid > u16::MAX as u32 {
        return None;
    }
    let map = word(bytes, 0)? as usize;
    let index = (hid >> 5) as usize;
    if index > word(bytes, map)? as usize {
        return None;
    }
    let slot = map + 4 + (index - 1) * 2;
    let start = word(bytes, slot)? as usize;
    let end = word(bytes, slot + 2)? as usize;
    if start < 12 || end > map {
        return None;
    }
    bytes.get(start..end)
}

fn subnode(bytes: &[u8], key: u32) -> Option<u64> {
    subnode_id(bytes, key).filter(|bid| bid & 2 == 0)
}

fn subnode_id(bytes: &[u8], key: u32) -> Option<u64> {
    if bytes.get(..2)? != [2, 0] {
        return None;
    }
    let count = word(bytes, 2)? as usize;
    let row = bytes
        .get(8..8 + count * 24)?
        .as_chunks::<24>()
        .0
        .iter()
        .find(|&row| dword(row, 0) == Some(key))?;
    qword(row, 8)
}

struct Node {
    id: u32,
    parent: u32,
    bid: u64,
    sub: u64,
}

struct Properties<'a> {
    heap: &'a [u8],
    rows: &'a [u8],
}

impl<'a> Properties<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        if data.get(2..4)? != [0xec, 0xbc] {
            return None;
        }
        let header = heap(data, dword(data, 4)?)?;
        // Property context BTH, two-byte keys, six-byte records, leaf root.
        if header.get(..4)? != [0xb5, 2, 6, 0] {
            return None;
        }
        let rows = heap(data, dword(header, 4)?)?;
        if rows.len() % 8 != 0 {
            return None;
        }
        Some(Self { heap: data, rows })
    }

    fn entry(&self, id: u16) -> Option<(u16, u32)> {
        let row = self
            .rows
            .as_chunks::<8>()
            .0
            .iter()
            .find(|&r| word(r, 0) == Some(id))?;
        Some((word(row, 2)?, dword(row, 4)?))
    }

    fn local(&self, id: u16) -> Option<String> {
        let (kind, key) = self.entry(id)?;
        if kind == 0x102 {
            return None;
        }
        decode(kind, heap(self.heap, key)?)
    }

    fn time(&self, id: u16) -> Option<String> {
        let (0x40, key) = self.entry(id)? else {
            return None;
        };
        filetime(i64::try_from(qword(heap(self.heap, key)?, 0)?).ok()?)
    }
}

fn attachment(blocks: &mut Blocks, row: &[u8]) -> Option<Attachment> {
    let bid = qword(row, 8)?;
    if bid & 2 != 0 {
        return None;
    }
    let data = blocks.read(bid)?;
    let props = Properties::read(&data)?;
    let mut att = Attachment {
        name: [0x3707, 0x3704, 0x3001]
            .iter()
            .find_map(|&id| props.local(id))
            .unwrap_or_default(),
        mime: props.local(0x370e).unwrap_or_default(),
        size: props
            .entry(0x0e20)
            .and_then(|(kind, v)| (kind == 3).then_some(v as u64)),
        preview: None,
    };
    // Only by-value attachments have an independent binary stream. Do not
    // dereference linked paths or recursively decode embedded messages.
    if let Some((0x102, key)) = props.entry(0x3701) {
        if key & 31 == 0 {
            if let Some(bytes) = heap(&data, key) {
                att.size = Some(bytes.len() as u64);
                att.set_preview(bytes);
            }
        } else if let Some(directory) = qword(row, 16)
            .filter(|n| n & 2 != 0)
            .and_then(|n| blocks.read(n))
        {
            if let Some(id) = subnode(&directory, key) {
                if let Some((_, _, size)) = blocks.lookup(id) {
                    if size <= PREVIEW_BYTES {
                        if let Some(bytes) = blocks.read(id) {
                            att.size = Some(bytes.len() as u64);
                            att.set_preview(&bytes);
                        }
                    }
                }
            }
        }
    }
    Some(att)
}

// Recipient table contexts store display names separately from SMTP
// addresses. Resolve only inline row matrices and single-heap strings.
fn recipients(data: &[u8], record: &mut Message) -> Option<()> {
    if data.get(2..4)? != [0xec, 0x7c] {
        return None;
    }
    let info = heap(data, dword(data, 4)?)?;
    if *info.first()? != 0x7c {
        return None;
    }
    let descriptors = info.get(22..22 + 8 * usize::from(*info.get(1)?))?;
    let bitmap = usize::from(word(info, 6)?);
    let width = usize::from(word(info, 8)?);
    let rows = heap(data, dword(info, 14)?)?;
    if width <= bitmap || rows.len() % width != 0 {
        return None;
    }
    let column = |id| {
        descriptors
            .as_chunks::<8>()
            .0
            .iter()
            .find(|&col| word(col, 2) == Some(id) && col[6] == 4)
    };
    let kind = column(0x0c15)?;
    let address = column(0x39fe).or_else(|| column(0x3003))?;
    let encoding = word(address, 0)?;
    if word(kind, 0)? != 3 || !matches!(encoding, 0x1e | 0x1f) {
        return None;
    }
    // Deleted rows can remain in the matrix. Follow live row-index keys.
    let index = heap(data, dword(info, 10)?)?;
    if !index.starts_with(&[0xb5, 4, 4, 0]) {
        return None;
    }
    let references = heap(data, dword(index, 4)?)?;
    let display = column(0x3001);
    for reference in references.as_chunks::<8>().0.iter().take(128) {
        let slot = usize::try_from(dword(reference, 4)?).ok()?;
        let row = rows.get(slot.checked_mul(width)?..)?.get(..width)?;
        if dword(row, 0)? != dword(reference, 0)? {
            continue;
        }
        let value = |col: &[u8]| {
            let bit = usize::from(col[7]);
            if row.get(bitmap + bit / 8)? & (128 >> (bit % 8)) == 0 {
                return None;
            }
            dword(row.get(..bitmap)?, usize::from(word(col, 4)?))
        };
        if let (Some(role), Some(hid)) = (value(kind), value(address)) {
            if let Some(bytes) = heap(data, hid).filter(|bytes| bytes.len() <= 1024) {
                if let Some(smtp) = decode(encoding, bytes) {
                    let name = display.and_then(|col| {
                        let bytes = heap(data, value(col)?)?;
                        if bytes.len() > 1024 {
                            return None;
                        }
                        decode(word(col, 0)?, bytes)
                    });
                    record.recipient(role, name.as_deref(), &smtp);
                }
            }
        }
    }
    Some(())
}

fn message(blocks: &mut Blocks, node: &Node, out: &mut Output<'_>) -> Option<()> {
    if node.bid & 2 != 0 {
        return None;
    }
    let data = blocks.read(node.bid)?;
    let props = Properties::read(&data)?;
    let mut subs = None;
    let mut incomplete = false;
    let field = |id| {
        let (kind, key) = props.entry(id)?;
        if kind == 0x102 && id != HTML {
            return None;
        }
        if key & 31 == 0 {
            return decode(kind, heap(&data, key)?);
        }
        if node.sub & 2 == 0 {
            return None;
        }
        if subs.is_none() {
            subs = blocks.read(node.sub);
        }
        let Some((bytes, clipped)) = subs
            .as_deref()
            .and_then(|s| subnode_id(s, key))
            .and_then(|bid| blocks.property(bid))
        else {
            incomplete = true;
            return None;
        };
        incomplete |= clipped;
        decode(kind, &bytes)
    };
    match out {
        Output::Index(text) => append_message(text, field),
        Output::View(view) => {
            let mut record = Message::mapi(node.id, Some(node.parent), field);
            record.truncated = incomplete;
            record.sent = props.time(0x0039);
            record.received = props.time(0x0e06);
            if subs.is_none() && node.sub & 2 != 0 {
                subs = blocks.read(node.sub);
            }
            if let Some(directory) = subs.as_deref().filter(|d| d.starts_with(&[2, 0])) {
                let count = word(directory, 2).unwrap_or_default() as usize;
                let rows = directory.get(8..8 + count * 24);
                if rows.is_none() {
                    record.incomplete_attachments = true;
                }
                if let Some(id) = subnode(directory, 0x692) {
                    if let Some(table) = blocks.read(id) {
                        recipients(&table, &mut record);
                    }
                }
                for row in rows
                    .unwrap_or_default()
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .filter(|&row| dword(row, 0).is_some_and(|id| id & 31 == 5))
                    .take(MAX_ATTACHMENTS + 1)
                {
                    if record.attachments.len() >= MAX_ATTACHMENTS {
                        record.incomplete_attachments = true;
                        break;
                    }
                    if let Some(a) = attachment(blocks, row) {
                        record.attachments.push(a);
                    } else {
                        record.incomplete_attachments = true;
                    }
                }
            } else if node.sub != 0 {
                record.incomplete_attachments = true;
            }
            if props.entry(0x0e1b).is_some_and(|(_, v)| v != 0) && record.attachments.is_empty() {
                record.incomplete_attachments = true;
            }
            view.push(record);
        }
    }
    Some(())
}

pub(super) fn extract(mut reader: RangeReader, data: &[u8], out: &mut Output<'_>) -> Option<()> {
    if *data.get(512)? != 0x80 || crc(data.get(8..524)?) != dword(data, 524)? {
        return None;
    }
    let logical_len = qword(data, 184)?;
    if logical_len > reader.len || logical_len < 528 {
        return None;
    }
    reader.len = logical_len;
    let mut nodes = Vec::new();
    let mut folders = Vec::new();
    walk_nodes(&mut reader, reference(data, 216)?, |row| {
        let node = Node {
            id: dword(row, 0)?,
            bid: qword(row, 8)?,
            sub: qword(row, 16)?,
            parent: dword(row, 24)?,
        };
        match node.id & 31 {
            // NID_TYPE_NORMAL_MESSAGE excludes hidden folder-associated items.
            4 if nodes.len() < MAX_MESSAGES => nodes.push(node),
            4 => {
                out.truncate();
                return Some(false);
            }
            2 if matches!(out, Output::View(_)) => {
                if folders.len() < MAX_FOLDERS {
                    folders.push(node);
                } else {
                    out.truncate();
                }
            }
            _ => (),
        }
        Some(true)
    })?;
    if nodes.is_empty() && folders.is_empty() {
        return Some(());
    }
    let mut blocks = Blocks {
        reader,
        root: reference(data, 232)?,
        remaining: 64 * 1024 * 1024,
    };
    if let Output::View(view) = out {
        for folder in folders {
            let name = blocks
                .read(folder.bid)
                .and_then(|d| Properties::read(&d)?.local(0x3001))
                .unwrap_or_default();
            view.folder(folder.id, Some(folder.parent), name);
        }
    }
    let mut parsed = nodes.is_empty();
    for node in nodes {
        if out.full() {
            out.truncate();
            break;
        }
        if message(&mut blocks, &node, out).is_some() {
            parsed = true;
        } else {
            out.skipped();
        }
    }
    parsed.then_some(())
}
