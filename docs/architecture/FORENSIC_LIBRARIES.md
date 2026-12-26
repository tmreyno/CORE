# Forensic library ownership

The [Cargo workspace](../../Cargo.toml) lists the application, eleven
`ffx-*` libraries and two native bindings. Begin with the public functions in
each crate's `src/lib.rs`. Keep format parsing and byte access reusable
without any Tauri window or application database.

| Library | Responsibilities |
| --- | --- |
| [ffx-formats](../../crates/ffx-formats/src/lib.rs) | Format definitions and identification |
| [ffx-errors](../../crates/ffx-errors/src/lib.rs) | Common forensic errors |
| [ffx-common](../../crates/ffx-common/src/lib.rs) | Hashing, evidence byte sources, segmented I/O, virtual filesystems and filesystem drivers |
| [ffx-containers](../../crates/ffx-containers/src/lib.rs) | Unified container access and entry sources |
| [ffx-ad1](../../crates/ffx-ad1/src/lib.rs) | AD1 metadata, entry access and verification |
| [ffx-ewf](../../crates/ffx-ewf/src/lib.rs) | E01, L01, Ex01 and Lx01 parsing and reads |
| [ffx-l01-writer](../../crates/ffx-l01-writer/src/lib.rs) | Logical evidence creation |
| [ffx-aff4](../../crates/ffx-aff4/src/lib.rs) | AFF4 image reading and writing |
| [ffx-raw](../../crates/ffx-raw/src/lib.rs) | Raw image and segmented disk access |
| [ffx-archive](../../crates/ffx-archive/src/lib.rs) | Archive parsing and extraction, including ZIP, 7z, RAR, TAR and ISO |
| [ffx-ufed](../../crates/ffx-ufed/src/lib.rs) | UFD, UFDR, UFDX and UFED ZIP access |

## Where desktop behavior belongs

The `src-tauri/src/adapters/` modules re-export the format libraries and supply
application-specific integration. The AD1 adapter injects companion-log lookup.
The UFED and archive adapters exchange implementations at startup to avoid a
circular crate dependency. Nested archive caching and byte-range validation are
shared between the desktop archive commands and the hash service.

The [libewf-ffi](../../libewf-ffi) and [sevenzip-ffi](../../sevenzip-ffi)
packages bind native implementations. The root manifest points libarchive
dependencies to [local patches](../../patches). Keep native library upgrades
separate from application moves so interoperability changes are traceable.

## Checking a change

Use synthetic images and expected values. Confirm whether a digest covers
logical media bytes, physical segment bytes, an AD1 verification stream or
a single file entry before comparing results. Maintain segment ordering and
reject incomplete reads. Compare the source again after an export.

```sh
cargo test --locked -p ffx-common -p ffx-containers
cargo test --locked -p ffx-ewf
cargo test --locked -p core-ffx --test ewf_roundtrip
cargo test --locked -p core-ffx --lib services:: -- --test-threads=1
cargo test --locked --workspace --no-fail-fast -- --test-threads=1
```

The [E01 round-trip test](../../src-tauri/tests/ewf_roundtrip.rs) reads
compressed and uncompressed native images with the Rust reader. It checks
cross-chunk reads and excludes padding from digests. The service tests use
known SHA-256 results for source hashing, ordered raw segment read-back and
verified export. See the [verification model](../HASH_VERIFICATION_MODEL.md)
for the relationship between evidence and verification records.
