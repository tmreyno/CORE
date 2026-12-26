//! Text decoding shared by the evidence viewer and search.

// Only infer a byte order for a sustained run of ASCII-dominant wide text.
// Mixed or binary data with incidental NULs must not trigger UTF-16 decoding.
pub(crate) fn inferred_utf16_le(bytes: &[u8]) -> Option<bool> {
    let sample = &bytes[..bytes.len().min(4096)];
    let count = sample.len() / 2;
    if count < 8 || !sample.contains(&0) {
        return None;
    }
    let mut ascii = [0usize; 2];
    for pair in sample.chunks_exact(2) {
        if pair == [0, 0] {
            return None;
        }
        for i in 0..2 {
            if pair[1 - i] == 0 && (pair[i].is_ascii_graphic() || pair[i].is_ascii_whitespace()) {
                ascii[i] += 1;
            }
        }
    }
    ascii
        .iter()
        .position(|n| n * 10 >= count * 8)
        .map(|i| i == 0)
}

/// Count bytes in the original stream. The length of a UTF-8 display
/// string changes when decoding wide characters or replacing bad bytes.
pub(crate) fn decode_page(
    prefix: &[u8],
    data: &[u8],
    offset: u64,
    max_chars: usize,
    at_end: bool,
) -> Result<(String, usize), String> {
    let (wide, bom) = match prefix {
        [0xff, 0xfe, 0, 0, ..] | [0, 0, 0xfe, 0xff, ..] => (None, 0),
        [0xff, 0xfe, ..] => (Some(true), 2),
        [0xfe, 0xff, ..] => (Some(false), 2),
        [0xef, 0xbb, 0xbf, ..] => (None, 3),
        _ => (inferred_utf16_le(prefix), 0),
    };
    let mut used = if offset == 0 { bom.min(data.len()) } else { 0 };
    let input = &data[used..];
    let mut text = String::new();
    if let Some(little) = wide {
        if !offset.is_multiple_of(2) {
            return Err("UTF-16 requires an even byte offset".into());
        }
        let units = input.chunks_exact(2).map(|pair| {
            let bytes = [pair[0], pair[1]];
            if little {
                u16::from_le_bytes(bytes)
            } else {
                u16::from_be_bytes(bytes)
            }
        });
        for item in char::decode_utf16(units).take(max_chars) {
            // Re-read an incomplete pair on the next page.
            if !at_end
                && used + 2 == data.len()
                && matches!(&item, Err(e) if (0xd800..=0xdbff).contains(&e.unpaired_surrogate()))
            {
                break;
            }
            let ch = item.unwrap_or(char::REPLACEMENT_CHARACTER);
            used += 2 * ch.len_utf16();
            text.push(ch);
        }
        if at_end && used + 1 == data.len() && text.chars().count() < max_chars {
            text.push(char::REPLACEMENT_CHARACTER);
            used += 1;
        }
    } else {
        let mut left = max_chars;
        for chunk in input.utf8_chunks() {
            for ch in chunk.valid().chars().take(left) {
                text.push(ch);
                used += ch.len_utf8();
                left -= 1;
            }
            if left == 0 {
                break;
            }
            let invalid = chunk.invalid();
            if !invalid.is_empty() {
                if !at_end
                    && used + invalid.len() == data.len()
                    && std::str::from_utf8(invalid).is_err_and(|e| e.error_len().is_none())
                {
                    break;
                }
                used += invalid.len();
                text.push(char::REPLACEMENT_CHARACTER);
                left -= 1;
            }
        }
    }
    Ok((text, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_pages_use_source_offsets_and_keep_the_initial_byte_order() {
        let text = "Version=1\r\nEventType=Example\r\n🌿漢字";
        for little in [true, false] {
            for bom in [false, true] {
                let mut data = vec![];
                if bom {
                    data.extend(if little { [255, 254] } else { [254, 255] });
                }
                for u in text.encode_utf16() {
                    data.extend(if little {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    });
                }
                let mut at = 0;
                let mut output = String::new();
                while at < data.len() {
                    let (page, used) = decode_page(&data, &data[at..], at as u64, 3, true).unwrap();
                    assert!(used > 0 && used % 2 == 0);
                    assert!(page.chars().count() <= 3);
                    output.push_str(&page);
                    at += used;
                }
                assert_eq!(output, text);
                assert_eq!(at, data.len());
            }
        }
    }

    #[test]
    fn incomplete_units_wait_for_the_next_page_and_malformed_bytes_advance_once() {
        let utf16 = [0xff, 0xfe, 65, 0, 0x3c, 0xd8, 0x3f, 0xdf];
        assert_eq!(
            decode_page(&utf16, &utf16[..6], 0, 10, false).unwrap(),
            ("A".into(), 4)
        );
        assert_eq!(
            decode_page(&utf16, &utf16[4..], 4, 1, true).unwrap(),
            ("🌿".into(), 4)
        );
        assert_eq!(
            decode_page(&utf16, &[65], 8, 1, true).unwrap(),
            ("�".into(), 1)
        );
        let utf8 = b"a\xf0\x9f";
        assert_eq!(
            decode_page(utf8, utf8, 0, 3, false).unwrap(),
            ("a".into(), 1)
        );
        assert_eq!(
            decode_page(b"a", b"a\xffz", 0, 2, true).unwrap(),
            ("a�".into(), 2)
        );
        assert_eq!(
            decode_page(b"a", b"z", 2, 1, true).unwrap(),
            ("z".into(), 1)
        );
    }
}
