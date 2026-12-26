# Containers Module

Evidence container lifecycle and management.

## Architecture

This module provides a unified API over format-specific parsers (ad1, ewf, raw, ufed, archive) and exposes container discovery, info, verification, and extraction.

[mod.rs](mod.rs) re-exports [ffx-containers](../../../../crates/ffx-containers/src/lib.rs).
Look under that crate for operation dispatch, scanning, companion detection,
types, traits and file-like byte sources.

## Supported Container Kinds

- AD1
- E01/Ex01
- L01/Lx01
- Raw
- Archive
- UFED

## Lifecycle

1) Discovery -> `scan_directory*`
2) Detection -> `detect_container`
3) Info -> `info()` / `info_fast()`
4) Verify -> `verify()`
5) Extract -> `extract()` (ZIP extraction for archives)

## Notes

- Scans use extension-based detection for speed
- `detect_container` performs format-specific checks and may be stricter
- Additional formats are surfaced during scanning but may not have full parsing yet
