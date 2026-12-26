//! Follow the current presentation's persist directory. Incremental saves may
//! leave earlier copies of slides and text in the PowerPoint Document stream.
use super::*;
use std::collections::HashMap;

fn record<'a>(bytes: &mut &'a [u8]) -> Parsed<(u16, u16, &'a [u8])> {
    let header = take(bytes, 8)?;
    let len = dword_at(header, 4)? as usize;
    Ok((
        word_at(header, 0)? >> 4,
        word_at(header, 2)?,
        take(bytes, len)?,
    ))
}

fn object(data: &[u8], offset: usize, expected: u16) -> Parsed<&[u8]> {
    let mut rest = data.get(offset..).ok_or(FAILED)?;
    let (_, kind, body) = record(&mut rest)?;
    if kind != expected {
        return Err(FAILED);
    }
    Ok(body)
}

pub(super) fn text(ole: &mut Ole<'_>) -> Parsed<String> {
    let user = stream(ole, "/Current User")?;
    let current = object(&user, 0, 4086)?;
    match dword_at(current, 4)? {
        0xf3d1_c4df => return Err("encrypted"),
        0xe391_c05f => {}
        _ => return Err(FAILED),
    }
    let data = stream(ole, "/PowerPoint Document")?;
    let mut edit = dword_at(current, 8)? as usize;
    let mut offsets = HashMap::new();
    let mut doc_id = None;
    let mut budget = MAX_SOURCE;
    for _ in 0..1024 {
        let atom = object(&data, edit, 4085)?;
        if atom.len() >= 32 && dword_at(atom, 28)? != 0 {
            return Err("encrypted");
        }
        doc_id.get_or_insert(dword_at(atom, 16)?);
        let pos = dword_at(atom, 12)? as usize;
        let mut dir = data.get(pos..edit).ok_or(FAILED)?;
        let (_, kind, mut entries) = record(&mut dir)?;
        if !matches!(kind, 6001 | 6002) {
            return Err(FAILED);
        }
        budget = budget.checked_sub(entries.len()).ok_or(FAILED)?;
        while !entries.is_empty() {
            let entry = dword_at(take(&mut entries, 4)?, 0)?;
            let first = entry & 0xfffff;
            let count = entry >> 20;
            if offsets.len() + count as usize > 131_072 {
                return Err("oversized");
            }
            for id in first..first + count {
                let pos = dword_at(take(&mut entries, 4)?, 0)? as usize;
                offsets.entry(id).or_insert(pos);
            }
        }
        let prev = dword_at(atom, 8)? as usize;
        if prev >= edit {
            return Err(FAILED);
        }
        edit = prev;
        if edit == 0 {
            break;
        }
    }
    if edit != 0 {
        return Err("oversized");
    }

    let resolve = |id: u32, kind| object(&data, *offsets.get(&id).ok_or(FAILED)?, kind);
    let mut doc = resolve(doc_id.ok_or(FAILED)?, 1000)?;
    let mut out = String::new();
    let mut slide_budget = MAX_SOURCE;
    while !doc.is_empty() && out.len() < MAX_TEXT {
        let (instance, kind, mut list) = record(&mut doc)?;
        // Only slides. Masters and notes use the same container type.
        if kind == 4080 && instance == 0 {
            while !list.is_empty() && out.len() < MAX_TEXT {
                let (_, ty, body) = record(&mut list)?;
                if ty == 1011 {
                    let slide = resolve(dword_at(body, 0)?, 1006)?;
                    slide_budget = slide_budget.checked_sub(slide.len()).ok_or(FAILED)?;
                    append(&mut out, 1006, slide, 0)?;
                } else if matches!(ty, 4000 | 4008) {
                    append(&mut out, ty, body, 0)?;
                }
            }
        }
    }
    Ok(out)
}

fn append(out: &mut String, kind: u16, mut data: &[u8], depth: u8) -> Parsed<()> {
    if depth > 32 {
        return Err(FAILED);
    }
    match kind {
        // Slide -> PPDrawing -> OfficeArt drawing / group / shape / textbox.
        1006 | 1036 | 0xf002..=0xf004 | 0xf00d => {
            while !data.is_empty() && out.len() < MAX_TEXT {
                let (_, child, payload) = record(&mut data)?;
                append(out, child, payload, depth + 1)?;
            }
        }
        4000 => {
            if !data.len().is_multiple_of(2) {
                return Err(FAILED);
            }
            for ch in unicode(data) {
                push(out, ch);
            }
            push(out, '\n');
        }
        4008 => {
            for ch in data {
                push(out, char::from(*ch));
            }
            push(out, '\n');
        }
        _ => {}
    }
    Ok(())
}
