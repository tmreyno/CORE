# EWF Parser Module

Expert Witness Format (E01/Ex01) and EnCase Logical (L01/Lx01) parsing.

The [desktop adapter](mod.rs) exposes EWF reads and maps parsed values into [desktop metadata](parser/metadata.rs).
The [ffx-ewf crate](../../../../crates/ffx-ewf/src/lib.rs) owns the format implementation.

## Capabilities

- Segment discovery and metadata
- Hash verification (stored vs computed)
- Chunked read operations
- L01/Lx01 logical evidence support

## Notes

E01 and L01 share the EVF container family. L01 is logical (file-based) while E01 is physical (sector-based). Detection distinguishes them by signature and section semantics.
