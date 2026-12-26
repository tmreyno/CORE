# UFED Module

Cellebrite UFED extraction parsing.

The [desktop adapter](mod.rs) installs the archive operations bridge for UFED ZIP input.
The [ffx-ufed crate](../../../../crates/ffx-ufed/src/lib.rs) owns the format implementation.

## Supported Inputs

- `.ufd` metadata files
- `.ufdr` report packages
- ZIP-based UFED extractions (collection sets)

## Capabilities

- Device and extraction metadata
- Associated file listings for tree display
- Hash metadata extraction when present
