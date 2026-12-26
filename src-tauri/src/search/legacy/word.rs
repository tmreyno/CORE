//! Read the current Word main story in logical order via FibRgFcLcb97.fcClx.
use super::*;

pub(super) fn text(ole: &mut Ole<'_>) -> Parsed<String> {
    let doc = stream(ole, "/WordDocument")?;
    let flags = word_at(&doc, 10)?;
    if flags & 0x8100 != 0 {
        return Err("encrypted");
    }
    if word_at(&doc, 0)? != 0xa5ec || word_at(&doc, 2)? < 0xc1 {
        return Err("unsupported");
    }
    let table = stream(
        ole,
        if flags & 0x200 != 0 {
            "/1Table"
        } else {
            "/0Table"
        },
    )?;
    let ccp = dword_at(&doc, 76)? as usize;
    let offset = dword_at(&doc, 418)? as usize;
    let len = dword_at(&doc, 422)? as usize;
    let mut clx = table
        .get(offset..)
        .and_then(|s| s.get(..len))
        .ok_or(FAILED)?;
    while clx.first() == Some(&1) {
        let size = usize::from(word_at(clx, 1)?);
        take(&mut clx, size + 3)?;
    }
    if clx.first() != Some(&2) || dword_at(clx, 1)? as usize != clx.len() - 5 {
        return Err(FAILED);
    }
    let plc = &clx[5..];
    let size = plc.len().checked_sub(4).ok_or(FAILED)?;
    if size % 12 != 0 || dword_at(plc, 0)? != 0 {
        return Err(FAILED);
    }
    let pieces = size / 12;
    if dword_at(plc, 4 * pieces)? < ccp as u32 {
        return Err(FAILED);
    }

    let mut out = String::new();
    // A field instruction may include paths and commands absent from the result.
    let mut fields = Vec::new();
    let mut hidden = 0;
    let mut cp = 0;
    for i in 0..pieces {
        if out.len() >= MAX_TEXT || cp == ccp {
            break;
        }
        let end = (dword_at(plc, 4 * (i + 1))? as usize).min(ccp);
        if end <= cp || end > doc.len() {
            return Err(FAILED);
        }
        let fc = dword_at(plc, 4 * (pieces + 1) + i * 8 + 2)?;
        let compressed = fc & 0x4000_0000 != 0;
        let mut start = (fc & 0x3fff_ffff) as usize;
        let mut n = end - cp;
        if compressed {
            start /= 2;
        } else {
            n *= 2;
        }
        if start < dword_at(&doc, 24)? as usize {
            return Err(FAILED);
        }
        let raw = doc.get(start..start + n).ok_or(FAILED)?;
        let mut emit = |ch| -> Parsed<()> {
            match ch {
                '\u{13}' if fields.len() >= 256 => return Err(FAILED),
                '\u{13}' => {
                    fields.push(true);
                    hidden += 1;
                }
                '\u{14}' => {
                    if let Some(value) = fields.last_mut() {
                        if *value {
                            hidden -= 1;
                            *value = false;
                        }
                    }
                }
                '\u{15}' => {
                    if fields.pop() == Some(true) {
                        hidden -= 1;
                    }
                }
                _ if hidden == 0 => push(&mut out, ch),
                _ => {}
            }
            Ok(())
        };
        if compressed {
            raw.iter().copied().map(word_char).try_for_each(emit)?;
        } else {
            unicode(raw).try_for_each(&mut emit)?;
        }
        cp = end;
    }
    Ok(out)
}

// MS-DOC FcCompressed uses single-byte Unicode with special punctuation.
fn word_char(b: u8) -> char {
    const UPPER: [char; 32] = [
        '€', '�', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '�', 'Ž', '�', '�', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '�', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&b) {
        UPPER[(b - 0x80) as usize]
    } else {
        char::from(b)
    }
}
