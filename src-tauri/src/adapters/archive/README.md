# Archive Module

Archive detection and metadata parsing (ZIP/7z/RAR and common compressed formats).

The [desktop adapter](mod.rs) installs UFED-in-ZIP detection. [Nested entry reads](nested.rs) and command handlers share one temporary extraction cache.
The [ffx-archive crate](../../../../crates/ffx-archive/src/lib.rs) owns the format implementation.

## Supported Operations

- Format detection by signature
- Metadata extraction (entry counts, encryption flags, segment info)
- ZIP entry verification (CRC32)
- ZIP extraction to a safe output directory
