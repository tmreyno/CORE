use super::{wide, word, Parsed, FAILED, MAX_CONTENT_SIZE};

const SHELL_LINK: &[u8] = b"\x4c\0\0\0\x01\x14\x02\0\0\0\0\0\xc0\0\0\0\0\0\0\x46";

fn size(data: &[u8]) -> Parsed<usize> {
    Ok(u16::from_le_bytes(*data.first_chunk::<2>().ok_or(FAILED)?) as usize)
}
fn ansi(data: &[u8]) -> String {
    String::from_utf8_lossy(data.split(|&b| b == 0).next().unwrap_or_default()).into_owned()
}

// Parse the LinkInfo path and StringData fields. ID lists, tracking blocks
// and unused bytes must not be mistaken for user-supplied strings.
pub(super) fn link(data: &[u8]) -> Parsed<String> {
    let mut text = String::new();
    for (_, value) in fields(data)? {
        text.push_str(&value);
        text.push('\n');
    }
    Ok(text)
}

pub(super) fn fields(data: &[u8]) -> Parsed<Vec<(&'static str, String)>> {
    if !data.starts_with(SHELL_LINK) {
        return Err(FAILED);
    }
    let flags = word(data, 20)?;
    let mut tail = data.get(76..).ok_or(FAILED)?;
    if flags & 1 != 0 {
        tail = tail.get(2 + size(tail)?..).ok_or(FAILED)?;
    }
    let mut fields = Vec::new();
    if flags & 2 != 0 {
        let len = word(tail, 0)?;
        let info = tail.get(..len).ok_or(FAILED)?;
        let header = word(info, 4)?;
        if header < 28 || header > len {
            return Err(FAILED);
        }
        for (narrow, unicode, label) in
            [(16, 28, "Local base path"), (24, 32, "Common path suffix")]
        {
            let u = if header >= 36 {
                word(info, unicode)?
            } else {
                0
            };
            let start = if u != 0 { u } else { word(info, narrow)? };
            if start == 0 {
                continue;
            }
            if start < header {
                return Err(FAILED);
            }
            let field = info.get(start..).ok_or(FAILED)?;
            let field = &field[..field.len().min(MAX_CONTENT_SIZE * 2)];
            let path = if u != 0 { wide(field) } else { ansi(field) };
            if !path.is_empty() {
                fields.push((label, path));
            }
        }
        tail = &tail[len..];
    }
    for (flag, label) in [
        (4, "Description"),
        (8, "Relative path"),
        (16, "Working directory"),
        (32, "Arguments"),
        (64, "Icon location"),
    ] {
        if flags & flag == 0 {
            continue;
        }
        let unicode = flags & 128 != 0;
        let len = size(tail)? * if unicode { 2 } else { 1 };
        let field = tail.get(2..2 + len).ok_or(FAILED)?;
        let value = if unicode { wide(field) } else { ansi(field) };
        fields.push((label, value));
        tail = &tail[2 + len..];
    }
    // Expandable environment target or icon path in a fixed-size ExtraData block.
    for _ in 0..32 {
        if tail.len() < 8 {
            break;
        }
        let len = word(tail, 0)?;
        if len < 8 || len > tail.len() {
            break;
        }
        if len == 788 && matches!(word(tail, 4)?, 0xa0000001 | 0xa0000007) {
            let label = if word(tail, 4)? == 0xa0000001 {
                "Environment target"
            } else {
                "Environment icon"
            };
            let path = wide(&tail[268..len]);
            fields.push((
                label,
                if path.is_empty() {
                    ansi(&tail[8..268])
                } else {
                    path
                },
            ));
        }
        tail = &tail[len..];
    }
    Ok(fields)
}

pub(super) fn custom_offsets(bytes: &[u8]) -> Parsed<Vec<usize>> {
    // A single known category (Frequent or Recent) delegates enumeration
    // to the shell. This valid file contains no embedded shortcut records.
    if bytes.len() == 24
        && word(bytes, 0)? == 2
        && word(bytes, 4)? == 1
        && word(bytes, 12)? == 1
        && matches!(word(bytes, 16)?, 1 | 2)
        && word(bytes, 20)? == 0xbabffbab
    {
        return Ok(Vec::new());
    }
    let offsets: Vec<_> = bytes
        .windows(SHELL_LINK.len())
        .enumerate()
        .filter_map(|(i, w)| (w == SHELL_LINK).then_some(i))
        .take(513)
        .collect();
    if offsets.is_empty() {
        return Err(FAILED);
    }
    Ok(offsets)
}

pub(super) fn custom(bytes: &[u8]) -> Parsed<String> {
    let offsets = custom_offsets(bytes)?;
    if offsets.is_empty() {
        return Ok(String::new());
    }
    let mut output = String::new();
    let mut parsed = false;
    for (i, &start) in offsets.iter().take(512).enumerate() {
        let end = offsets.get(i + 1).copied().unwrap_or(bytes.len());
        if let Ok(s) = link(&bytes[start..end]) {
            parsed = true;
            output.push_str(&s);
            output.push('\n');
        }
        if output.len() >= MAX_CONTENT_SIZE {
            break;
        }
    }
    if parsed {
        Ok(output)
    } else {
        Err(FAILED)
    }
}
