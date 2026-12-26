//! Streaming search of monotonically increasing unallocated ranges.
//! A PNG result means the critical chunk structure and CRCs were checked.
//! It does not certify that the compressed pixels decode or identify a file owner.

use crc32fast::Hasher;

const PNG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_CARVE: usize = 64 << 20;
const MAX_PENDING: usize = 32;
const MAX_NEEDLE: usize = 64 << 10;
static ZERO: [u8; 65536] = [0; 65536];

type Emit<'a> = dyn FnMut(u64, u64, &str) -> Result<(), String> + 'a;

pub(super) struct Scanner {
    needle: Vec<u8>,
    fallback: Vec<usize>,
    matched: usize,
    signature: usize,
    pending: Vec<Png>,
    next: Option<u64>,
    closed: bool,
}

impl Scanner {
    pub(super) fn new(needle: &[u8]) -> Result<Self, String> {
        if needle.is_empty() || needle.len() > MAX_NEEDLE {
            return Err("Search literal must contain 1 to 65536 bytes".into());
        }
        // KMP failure links retain overlapping hits and bound work on repeated prefixes.
        let mut fallback = vec![0; needle.len()];
        for i in 1..needle.len() {
            let mut n = fallback[i - 1];
            while n > 0 && needle[n] != needle[i] {
                n = fallback[n - 1];
            }
            fallback[i] = n + usize::from(needle[n] == needle[i]);
        }
        Ok(Self {
            needle: needle.to_vec(),
            fallback,
            matched: 0,
            signature: 0,
            pending: Vec::new(),
            next: None,
            closed: false,
        })
    }

    /// Offsets are absolute disk bytes. A gap ends the previous free run.
    /// Once a callback fails the scan cannot be resumed or reported complete.
    pub(super) fn push(
        &mut self,
        offset: u64,
        bytes: &[u8],
        emit: &mut Emit<'_>,
    ) -> Result<(), String> {
        if self.closed {
            return Err("The unallocated scan has ended or failed".into());
        }
        if bytes.is_empty() {
            return Ok(());
        }
        self.closed = true;
        let end = offset
            .checked_add(bytes.len() as u64)
            .ok_or("Scan offset overflow")?;
        if let Some(next) = self.next {
            if offset < next {
                return Err("Overlapping or out-of-order free ranges".into());
            }
            if offset != next {
                self.end_run(emit)?;
            }
        }
        let mut base = offset;
        for slab in bytes.chunks(ZERO.len()) {
            // Zero-filled clusters can still be part of an in-progress carve,
            // a binary search prefix, or a literal starting in the prior slab.
            if self.matched == 0 && self.needle[0] != 0 && slab == &ZERO[..slab.len()] {
                self.signature = 0;
                self.advance(slab, emit)?;
            } else {
                self.search(base, slab, emit)?;
            }
            base += slab.len() as u64;
        }
        self.next = Some(end);
        self.closed = false;
        Ok(())
    }

    fn search(&mut self, base: u64, slab: &[u8], emit: &mut Emit<'_>) -> Result<(), String> {
        let mut consumed = 0;
        for (i, &byte) in slab.iter().enumerate() {
            while self.matched > 0 && self.needle[self.matched] != byte {
                self.matched = self.fallback[self.matched - 1];
            }
            self.matched += usize::from(self.needle[self.matched] == byte);
            if self.matched == self.needle.len() {
                let len = self.matched as u64;
                emit(base + i as u64 + 1 - len, len, "literal")?;
                self.matched = self.fallback[self.matched - 1];
            }
            // Only the first byte of the PNG signature is 0x89.
            if byte == PNG[self.signature] {
                self.signature += 1;
            } else {
                self.signature = usize::from(byte == PNG[0]);
            }
            if self.signature == PNG.len() {
                self.signature = 0;
                self.advance(&slab[consumed..=i], emit)?;
                consumed = i + 1;
                if self.pending.len() >= MAX_PENDING {
                    return Err("Too many overlapping PNG candidates to scan safely".into());
                }
                self.pending
                    .push(Png::new(base + consumed as u64 - PNG.len() as u64));
            }
        }
        self.advance(&slab[consumed..], emit)
    }

    fn advance(&mut self, bytes: &[u8], emit: &mut Emit<'_>) -> Result<(), String> {
        let mut i = 0;
        while i < self.pending.len() {
            if let Some(kind) = self.pending[i].consume(bytes) {
                let png = self.pending.remove(i);
                emit(png.start, png.len as u64, kind)?;
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    fn end_run(&mut self, emit: &mut Emit<'_>) -> Result<(), String> {
        self.matched = 0;
        self.signature = 0;
        for png in self.pending.drain(..) {
            emit(png.start, png.len as u64, "png_partial")?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), String> {
        if self.closed {
            return Err("The unallocated scan has ended or failed".into());
        }
        self.closed = true;
        self.end_run(emit)
    }
}

// Keep only framing bytes and running CRCs. Never allocate from an untrusted
// chunk length or buffer an entire file across disk reads.
struct Png {
    start: u64,
    len: usize,
    pos: usize,
    header: [u8; 8],
    ihdr: [u8; 13],
    crc: [u8; 4],
    hash: Hasher,
    palette: bool,
    idat: bool,
    nonempty: bool,
    ended: bool,
}

impl Png {
    fn new(start: u64) -> Self {
        Self {
            start,
            len: PNG.len(),
            pos: 0,
            header: [0; 8],
            ihdr: [0; 13],
            crc: [0; 4],
            hash: Hasher::new(),
            palette: false,
            idat: false,
            nonempty: false,
            ended: false,
        }
    }

    fn size(&self) -> usize {
        u32::from_be_bytes(self.header[..4].try_into().unwrap()) as usize
    }

    fn valid_header(&mut self) -> bool {
        let size = self.size();
        let kind = &self.header[4..];
        if size > i32::MAX as usize
            || !kind.iter().all(u8::is_ascii_alphabetic)
            || !kind[2].is_ascii_uppercase()
        {
            return false;
        }
        if self.len == PNG.len() + 8 {
            return kind == b"IHDR" && size == 13;
        }
        let indexed = self.ihdr[9] == 3;
        match kind {
            b"PLTE" => {
                let ok = !self.palette
                    && !self.idat
                    && !matches!(self.ihdr[9], 0 | 4)
                    && (3..=768).contains(&size)
                    && size.is_multiple_of(3)
                    && (!indexed || size / 3 <= 1 << self.ihdr[8]);
                self.palette = true;
                ok
            }
            b"IDAT" => {
                self.idat = true;
                self.nonempty |= size != 0;
                !self.ended && (!indexed || self.palette)
            }
            b"IEND" => size == 0 && self.nonempty,
            _ => {
                self.ended |= self.idat;
                kind[0].is_ascii_lowercase()
            }
        }
    }

    fn valid_ihdr(&self) -> bool {
        let data = &self.ihdr;
        data[..8]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|b| i32::from_be_bytes(*b) > 0)
            && matches!(
                (data[9], data[8]),
                (0, 1 | 2 | 4 | 8 | 16) | (2 | 4 | 6, 8 | 16) | (3, 1 | 2 | 4 | 8)
            )
            && data[10] == 0
            && data[11] == 0
            && data[12] <= 1
    }

    fn consume(&mut self, input: &[u8]) -> Option<&'static str> {
        let mut bytes = &input[..input.len().min(MAX_CARVE - self.len)];
        while !bytes.is_empty() {
            if self.pos < 8 {
                let n = (8 - self.pos).min(bytes.len());
                self.header[self.pos..self.pos + n].copy_from_slice(&bytes[..n]);
                self.pos += n;
                self.len += n;
                bytes = &bytes[n..];
                if self.pos == 8 {
                    if !self.valid_header() {
                        return Some("png_invalid");
                    }
                    self.hash.update(&self.header[4..]);
                }
                continue;
            }
            let crc_start = 8 + self.size();
            if self.pos < crc_start {
                let n = (crc_start - self.pos).min(bytes.len());
                self.hash.update(&bytes[..n]);
                if &self.header[4..] == b"IHDR" {
                    self.ihdr[self.pos - 8..self.pos - 8 + n].copy_from_slice(&bytes[..n]);
                }
                self.pos += n;
                self.len += n;
                bytes = &bytes[n..];
                continue;
            }
            let i = self.pos - crc_start;
            let n = (4 - i).min(bytes.len());
            self.crc[i..i + n].copy_from_slice(&bytes[..n]);
            self.pos += n;
            self.len += n;
            bytes = &bytes[n..];
            if i + n == 4 {
                if std::mem::take(&mut self.hash).finalize() != u32::from_be_bytes(self.crc)
                    || (&self.header[4..] == b"IHDR" && !self.valid_ihdr())
                {
                    return Some("png_invalid");
                }
                if &self.header[4..] == b"IEND" {
                    return Some("png");
                }
                self.pos = 0;
            }
        }
        (self.len == MAX_CARVE).then_some("png_partial")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Hit = (u64, u64, String);

    fn run(needle: &[u8], runs: &[(u64, &[u8])], stride: usize) -> Result<Vec<Hit>, String> {
        let mut scanner = Scanner::new(needle)?;
        let mut hits = Vec::new();
        let mut emit = |at, len, kind: &str| {
            hits.push((at, len, kind.to_owned()));
            Ok(())
        };
        for &(mut at, data) in runs {
            for block in data.chunks(stride) {
                scanner.push(at, block, &mut emit)?;
                at += block.len() as u64;
            }
        }
        scanner.finish(&mut emit)?;
        hits.sort();
        Ok(hits)
    }

    fn chunk(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
        let mut frame = (bytes.len() as u32).to_be_bytes().to_vec();
        frame.extend(kind);
        frame.extend(bytes);
        frame.extend(crc32fast::hash(&frame[4..]).to_be_bytes());
        frame
    }

    const HEADER: &[u8] = &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0];
    // zlib-encoded unfiltered 1x1 grayscale row.
    const PIXEL: &[u8] = &[0x78, 0x9c, 0x63, 0x60, 0, 0, 0, 2, 0, 1];

    fn image() -> Vec<u8> {
        [
            PNG.as_slice(),
            &chunk(b"IHDR", HEADER),
            &chunk(b"IDAT", PIXEL),
            &chunk(b"IEND", &[]),
        ]
        .concat()
    }

    #[test]
    fn literal_overlaps_match_a_naive_reader_on_binary_data() {
        let data = b"ABABABABA\x00\x00\x00\x00\x00\x00AABABABA";
        for needle in [
            &b"ABA"[..],
            b"\0\0",
            b"A\0\0",
            b"\0\0A",
            b"ABABABA",
            b"A",
            b"X",
        ] {
            let expected: Vec<_> = data
                .windows(needle.len())
                .enumerate()
                .filter(|(_, b)| *b == needle)
                .map(|(i, _)| (i as u64 + 7, needle.len() as u64, "literal".into()))
                .collect();
            for stride in 1..=data.len() {
                assert_eq!(run(needle, &[(7, data)], stride).unwrap(), expected);
            }
        }
    }

    #[test]
    fn no_matches_bridge_allocated_gaps() {
        let payload = image();
        let runs = [
            (32, &b"CORE"[..]),
            (37, &b"310"[..]),
            (64, &payload[..6]),
            (100, &payload[6..]),
            (200, &payload[..43]),
            (244, &payload[43..]),
        ];
        assert_eq!(
            run(b"CORE310", &runs, 1).unwrap(),
            [(200, 43, "png_partial".into())]
        );
        assert_eq!(
            run(b"CORE310", &[(512, PNG)], 1).unwrap(),
            [(512, 8, "png_partial".into())]
        );
    }

    #[test]
    fn png_and_literal_survive_every_block_boundary() {
        let bytes = image();
        let input = [&b"abc\x89"[..], &bytes, b"CORE310", &bytes, b"after"].concat();
        let n = bytes.len() as u64;
        let at = (80u64 << 30) - input.len() as u64;
        let expected = [
            (at + 4, n, "png".into()),
            (at + 4 + n, 7, "literal".into()),
            (at + 11 + n, n, "png".into()),
        ];
        for stride in 1..=input.len() {
            assert_eq!(run(b"CORE310", &[(at, &input)], stride).unwrap(), expected);
        }
        for len in PNG.len()..bytes.len() {
            assert_eq!(
                run(b"absent", &[(1, &bytes[..len])], 1).unwrap(),
                [(1, len as u64, "png_partial".into())]
            );
        }
    }

    #[test]
    fn crc_header_palette_and_ordering_failures_are_not_complete_files() {
        let header = chunk(b"IHDR", HEADER);
        let idat = chunk(b"IDAT", PIXEL);
        let aux = chunk(b"tEXt", b"abc");
        let mut indexed = HEADER.to_vec();
        indexed[9] = 3;
        let mut zero_width = HEADER.to_vec();
        zero_width[3] = 0;
        let mut bad_crc = image();
        *bad_crc.last_mut().unwrap() ^= 1;
        let bad = [
            bad_crc,
            [PNG.as_slice(), &chunk(b"IHDR", &zero_width)].concat(),
            [PNG.as_slice(), &header, &header].concat(),
            [PNG.as_slice(), &header, &chunk(b"IEND", &[])].concat(),
            [PNG.as_slice(), &header, &chunk(b"PLTE", &[0, 1, 2])].concat(),
            [PNG.as_slice(), &chunk(b"IHDR", &indexed), &idat].concat(),
            [PNG.as_slice(), &header, &idat, &aux, &idat].concat(),
            [PNG.as_slice(), &header, &chunk(b"XXXX", &[])].concat(),
            [PNG.as_slice(), &header, b"\xff\xff\xff\xffIDAT"].concat(),
        ];
        for candidate in bad {
            let hits = run(b"absent", &[(0, &candidate)], 1).unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].2, "png_invalid");
            assert!((16..=candidate.len() as u64).contains(&hits[0].1));
        }
    }

    #[test]
    fn nested_signatures_and_zero_slabs_preserve_crc_and_exact_length() {
        let inner = image();
        let h = chunk(b"IHDR", HEADER);
        let text = chunk(b"teSt", &inner);
        let zeros = chunk(b"teSt", &ZERO);
        let data = [
            PNG.as_slice(),
            &h,
            &text,
            &zeros,
            &chunk(b"IDAT", &PIXEL[..2]),
            &chunk(b"IDAT", &PIXEL[2..]),
            &chunk(b"IEND", &[]),
        ]
        .concat();
        let offset = (PNG.len() + h.len() + 8) as u64;
        let first_zero = offset as usize + inner.len() + 4 + 8;
        let runs = [
            (0, &data[..first_zero]),
            (first_zero as u64, &data[first_zero..]),
        ];
        assert_eq!(
            run(b"absent", &runs, ZERO.len()).unwrap(),
            [
                (0, data.len() as u64, "png".into()),
                (offset, inner.len() as u64, "png".into())
            ]
        );
    }

    #[test]
    fn excessive_candidates_and_run_lengths_are_bounded() {
        let prefix = [
            PNG.as_slice(),
            &chunk(b"IHDR", HEADER),
            b"\x7f\xff\xff\xffIDAT",
        ]
        .concat();
        let many = prefix.repeat(MAX_PENDING + 1);
        assert!(run(b"absent", &[(0, &many)], 1)
            .unwrap_err()
            .contains("overlapping"));
        let mut candidate = Png::new(42);
        assert_eq!(candidate.consume(&prefix[8..]), None);
        for _ in 1..MAX_CARVE / ZERO.len() {
            assert_eq!(candidate.consume(&ZERO), None);
        }
        assert_eq!(candidate.consume(&ZERO), Some("png_partial"));
        assert_eq!(candidate.len, MAX_CARVE);
    }

    #[test]
    fn cancellation_overflow_and_replay_abort_the_scan() {
        assert!(Scanner::new(&[]).is_err());
        assert!(Scanner::new(&vec![1; MAX_NEEDLE + 1]).is_err());
        assert!(run(b"A", &[(u64::MAX, b"A")], 1).is_err());
        assert!(run(b"A", &[(10, b"AA"), (11, b"AA")], 1).is_err());
        let mut s = Scanner::new(b"A").unwrap();
        let mut cancel = |_, _, _: &str| Err("cancelled".to_owned());
        assert_eq!(s.push(1, b"A", &mut cancel).unwrap_err(), "cancelled");
        assert!(s.finish(&mut cancel).is_err());
        let mut s = Scanner::new(b"absent").unwrap();
        s.push(0, PNG, &mut cancel).unwrap();
        assert_eq!(s.finish(&mut cancel).unwrap_err(), "cancelled");
        assert!(s.finish(&mut cancel).is_err());
    }
}
