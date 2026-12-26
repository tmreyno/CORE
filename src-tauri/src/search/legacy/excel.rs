//! Read BIFF8 cells directly. Never allocate a grid using untrusted dimensions
//! or index stale strings just because they remain in the shared string table.
use super::*;

fn record<'a>(input: &mut &'a [u8]) -> Parsed<(u16, &'a [u8])> {
    let head = take(input, 4)?;
    let kind = word_at(head, 0)?;
    let data = take(input, usize::from(word_at(head, 2)?))?;
    if kind == 0x002f {
        return Err("encrypted");
    } // FilePass
    Ok((kind, data))
}

fn bof(input: &mut &[u8], expected: u16) -> Parsed<()> {
    let (kind, data) = record(input)?;
    if kind != 0x0809 || word_at(data, 2)? != expected {
        return Err(FAILED);
    }
    if word_at(data, 0)? != 0x0600 {
        return Err("unsupported");
    }
    Ok(())
}

pub(super) fn text(ole: &mut Ole<'_>) -> Parsed<String> {
    let name = if ole.is_stream("/Workbook") {
        "/Workbook"
    } else {
        "/Book"
    };
    let data = stream(ole, name)?;
    let mut input = data.as_slice();
    bof(&mut input, 5)?;
    let mut strings = Vec::new();
    let mut sheets = Vec::new();
    loop {
        let (kind, body) = record(&mut input)?;
        match kind {
            0x000a => break,
            0x0085 if body.get(5) == Some(&0) => {
                if sheets.len() >= 65536 {
                    return Err("oversized");
                }
                sheets.push(dword_at(body, 0)? as usize);
            }
            0x00fc => {
                let count = dword_at(body, 4)? as usize;
                if !strings.is_empty() || count > dword_at(body, 0)? as usize {
                    return Err(FAILED);
                }
                if count > 131_072 {
                    return Err("oversized");
                }
                let mut sst = Strings {
                    chunk: &body[8..],
                    rest: input,
                };
                for _ in 0..count {
                    strings.push(sst.read()?);
                }
            }
            _ => {}
        }
    }

    // Bound each sheet by the next referenced offset. Repeated or overlapping
    // offsets cannot force repeated scans of the same large record sequence.
    let global_end = data.len() - input.len();
    sheets.sort_unstable();
    sheets.push(data.len());
    let mut out = String::new();
    for pair in sheets.windows(2) {
        if pair[0] < global_end {
            return Err(FAILED);
        }
        let mut sheet = data.get(pair[0]..pair[1]).ok_or(FAILED)?;
        bof(&mut sheet, 0x10)?;
        loop {
            if out.len() >= MAX_TEXT {
                return Ok(out);
            }
            let (kind, cell) = record(&mut sheet)?;
            match kind {
                0x000a => break,
                0x00fd => {
                    let index = dword_at(cell, 6)? as usize;
                    append(&mut out, strings.get(index).ok_or(FAILED)?);
                }
                0x0204 | 0x0207 => {
                    let start = if kind == 0x0204 { 6 } else { 0 };
                    let mut string = Strings {
                        chunk: cell.get(start..).ok_or(FAILED)?,
                        rest: sheet,
                    };
                    append(&mut out, &string.read()?);
                }
                0x0203 => {
                    let value = cell.get(6..).and_then(|s| s.first_chunk()).ok_or(FAILED)?;
                    append(&mut out, &f64::from_le_bytes(*value).to_string());
                }
                0x0205 if cell.get(7) == Some(&0) => {
                    append(&mut out, if cell[6] == 0 { "FALSE" } else { "TRUE" });
                }
                0x027e => rk(&mut out, dword_at(cell, 6)?),
                0x00bd if cell.len() >= 12 && cell.len() % 6 == 0 => {
                    for item in cell[4..cell.len() - 2].as_chunks::<6>().0 {
                        rk(&mut out, dword_at(item, 2)?);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn append(out: &mut String, text: &str) {
    for ch in text.chars().take(MAX_TEXT.saturating_sub(out.len())) {
        push(out, ch);
    }
    push(out, '\n');
}

// BIFF RK numbers store either a signed 30-bit integer or the high bits of
// a double, with an optional factor of 100. Styles are intentionally ignored.
fn rk(out: &mut String, raw: u32) {
    let mut value = if raw & 2 != 0 {
        f64::from((raw as i32) >> 2)
    } else {
        f64::from_bits(u64::from(raw & !3) << 32)
    };
    if raw & 1 != 0 {
        value /= 100.0;
    }
    append(out, &value.to_string());
}

// BIFF8 CONTINUE records carry an extra encoding byte only when the break
// occurs inside the character array. Rich text formatting can also span records.
struct Strings<'a> {
    chunk: &'a [u8],
    rest: &'a [u8],
}

impl Strings<'_> {
    fn next(&mut self) -> Parsed<()> {
        let (kind, body) = record(&mut self.rest)?;
        if kind != 0x003c || body.is_empty() {
            return Err(FAILED);
        }
        self.chunk = body;
        Ok(())
    }

    fn read(&mut self) -> Parsed<String> {
        if self.chunk.is_empty() {
            self.next()?;
        }
        let mut remaining = usize::from(word_at(take(&mut self.chunk, 2)?, 0)?);
        let flags = take(&mut self.chunk, 1)?[0];
        let mut wide = flags & 1 != 0;
        let mut extra = 0;
        if flags & 8 != 0 {
            extra += 4 * usize::from(word_at(take(&mut self.chunk, 2)?, 0)?);
        }
        if flags & 4 != 0 {
            extra += dword_at(take(&mut self.chunk, 4)?, 0)? as usize;
        }
        let mut units = Vec::new();
        while remaining > 0 {
            if self.chunk.is_empty() {
                self.next()?;
                wide = match take(&mut self.chunk, 1)?[0] {
                    0 => false,
                    1 => true,
                    _ => return Err(FAILED),
                };
            }
            let stride = if wide { 2 } else { 1 };
            let n = remaining.min(self.chunk.len() / stride);
            if n == 0 {
                return Err(FAILED);
            }
            let chars = take(&mut self.chunk, n * stride)?;
            if wide {
                units.extend(
                    chars
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .copied()
                        .map(u16::from_le_bytes),
                );
            } else {
                units.extend(chars.iter().copied().map(u16::from));
            }
            remaining -= n;
        }
        while extra > 0 {
            if self.chunk.is_empty() {
                self.next()?;
            }
            let n = extra.min(self.chunk.len());
            take(&mut self.chunk, n)?;
            extra -= n;
        }
        Ok(String::from_utf16_lossy(&units))
    }
}
