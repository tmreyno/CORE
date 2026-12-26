# CORE-FFX Rust Backend

Tauri v2 backend for the CORE-FFX forensic file explorer.

## Module structure

See the [backend guide](../../docs/architecture/BACKEND.md) for feature
selection and lifecycle details, and [forensic libraries](../../docs/architecture/FORENSIC_LIBRARIES.md)
for processing crate ownership.

```text
main.rs               Executable entry
lib.rs                Feature dispatch and public Rust imports
app/                  Plugins, menus, desktop lifecycle and handler lists
commands/             Tauri commands, arguments and event dispatch
services/             Acquisition, hashing, verified export and cancellation
storage/              SQLite, project persistence, window sessions and recovery
project/              Project types and merge operations
adapters/             Format integration, companion logs and nested archives
infrastructure/       Logging, runtime paths and shared primitives
viewer/               Text, hex and document viewers
search/               Review indexing and queries
dedup/                Deduplication
processed/            Imported forensic databases
report/               Reports, templates and optional AI assistance
```

## Viewer/Document Module

The `viewer/document/` module provides universal file viewing capabilities:

```text
viewer/document/
├── mod.rs            # Document service and exports
├── universal/        # UniversalFormat detection and ViewerType hints
├── commands.rs       # Tauri viewer commands
├── types.rs          # Document types (DocumentContent, metadata)
├── error.rs          # Error handling
├── pdf/              # PDF viewing (lopdf)
├── docx/             # Word documents (docx-rs)
├── html.rs           # HTML viewing
├── markdown.rs       # Markdown viewing
├── exif.rs           # EXIF metadata extraction (kamadak-exif)
├── email.rs          # EML/MBOX parsing (mail-parser)
├── binary.rs         # PE/ELF/Mach-O analysis (goblin)
├── plist_viewer.rs   # Apple plist parsing (plist)
└── spreadsheet.rs    # Excel/CSV/ODS (calamine)
```

## Supported Formats

### Containers (Full Parsing)

| Format | Extensions | Module |
|--------|------------|--------|
| AD1 | `.ad1`, `.ad2`... | `adapters/ad1/` |
| E01/Ex01 | `.E01`, `.Ex01` | `adapters/ewf/` |
| L01/Lx01 | `.L01`, `.Lx01` | `adapters/ewf/` |
| Raw | `.dd`, `.raw`, `.img`, `.001` | `adapters/raw/` |
| UFED | `.ufd`, `.ufdr`, `.ufdx` | `adapters/ufed/` |
| Archives | `.zip`, `.7z`, `.rar` | `adapters/archive/` |

### Container/Archive Creation

| Format | Extensions | Module | Notes |
|--------|------------|--------|-------|
| E01/Ex01 | `.E01`, `.Ex01` | `commands/ewf_export.rs` via `libewf-ffi` | Physical disk images, Deflate/BZIP2 |
| L01 | `.L01` | `commands/l01_export.rs` via `adapters/l01_writer/` | Logical file collections, pure-Rust |
| 7z | `.7z` | `commands/archive_create/` via `sevenzip-ffi` | AES-256, LZMA2, multi-volume |

### Universal File Viewers

| Category | Formats | Crate |
|----------|---------|-------|
| Documents | PDF, DOCX, HTML, MD | lopdf, docx-rs |
| Images | PNG, JPEG, GIF, WebP, HEIC | image, kamadak-exif |
| Email | EML, MBOX | mail-parser |
| Binaries | PE, ELF, Mach-O | goblin |
| Data | Plist, JSON, XML | plist, serde_json |
| Spreadsheets | XLSX, CSV, ODS | calamine |

## Tauri Commands

Tauri commands are declared with `#[tauri::command]` and registered in
[app/full.rs](app/full.rs) and [app/acquire.rs](app/acquire.rs). See
[the contract guide](../../docs/architecture/COMMANDS.md) for the registration
inventory, payload checks and known exceptions.

## Report Outputs

| Format | Crate | Notes |
|--------|-------|-------|
| PDF | genpdf | Primary output |
| DOCX | docx-rs | Microsoft Word |
| HTML | native | Web viewing |
| Markdown | native | Plain text |
| Typst | typst | Optional feature: `typst-reports` |

AI features are gated by the `ai-assistant` feature flag.

## Build

```bash
cd src-tauri
cargo build --release
```

## Test

```bash
cd src-tauri
cargo test                              # All tests
cargo test viewer::document::           # Document module tests
cargo test --test project_compatibility # Existing case round-trip
cargo test --test ewf_roundtrip        # E01 interoperability
```

## Library Name

The crate is named `ffx_check_lib`. Use this for test imports:

```rust
use ffx_check_lib::viewer::document::universal::UniversalFormat;
```

## Key principles

1. Preserve read-only access to source evidence.
2. Use `crates/ffx-common/src/path_security.rs` for path validation.
3. Maintain existing event scopes, names and payload keys.
4. Propagate errors to the caller. Keep Tauri handles at the IPC boundary
   when moving operations into a service.
