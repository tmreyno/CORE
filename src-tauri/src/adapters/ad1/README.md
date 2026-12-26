# AD1 Parser Module

Parser for AccessData AD1 logical evidence containers.

The [desktop adapter](mod.rs) supplies the shared companion-log lookup to AD1 metadata operations.
The [ffx-ad1 crate](../../../../crates/ffx-ad1/src/lib.rs) owns the format implementation.

## Format Notes

- AD1 uses segmented files (`.ad1`, `.ad2`, ...)
- Segment header signature: `ADSEGMENTEDFILE`
- Logical header points to the first item record
- Items link via address chains (next item, first child, metadata)

## Capabilities

- `info` / `info_fast` for metadata
- Lazy tree listing via addresses (`get_tree`, `get_children`)
- Entry reads by path or direct address
- Hash verification and extraction with progress

## Key Types

- `TreeEntry` - Tree node with addresses for lazy loading
- `Ad1Info` - Container metadata
