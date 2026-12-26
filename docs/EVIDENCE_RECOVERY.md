# NTFS evidence recovery

Use this command on a verified E01 acquisition or a raw NTFS volume. It opens the source for reading, builds a separate report, and exports surviving data by digest. It runs without launching the GUI. The exact byte search covers unallocated clusters of the chosen volume. The command also records live file tails, named streams and residual directory entries.

## Running an examination

Keep the source write protected. Check the original acquisition manifest first. Use a separate trusted work directory with space for derived data. The parent directory must already exist and the result directory must be new. On Unix, use restrictive permissions for the parent and any saved logs.

```sh
umask 077
cargo build --locked --release -p ffx-ewf --bin core-recover
target/release/core-recover e01 /evidence/set.E01 2 /work/recovery 'Windows'
target/release/core-recover verify /work/recovery "$MANIFEST_SHA256"
```

Use the printed SHA-256 value for `MANIFEST_SHA256` and store it separately. Verification reopens the report and checks the exact manifest, inventory, file lengths, hashes and object references. It does not reread the source. Keep the query with the examination notes. The manifest records its byte length and digest.

To analyze a raw NTFS partition, use `core-recover raw /evidence/partition.img 0 /work/recovery 'literal'`. E01 partition numbers start at 1. The CORE desktop binary with the viewers feature accepts the same arguments after `--evidence-recovery`. No case database or GUI state is required.

## Interpreting recovery

* The MFT bitmap, record flags and update sequence must agree. The reader follows the MFT runlist in logical order and checks live cluster references against the volume bitmap. An unused slot alone does not establish deletion. Directory paths use retained names and parent sequences. A path can now belong to another record. The reader never opens that path to recover bytes.
* Identify each stream by the source set, partition, MFT record, sequence, attribute instance and name. A sequence number on an inactive record is the value observed in the image. A parent mismatch prevents an asserted path. A deleted parent makes an otherwise plausible path tentative. `live_matches` reports exact parent, sequence and name collisions. Unsafe names remain metadata. They never control export paths.
* A resident stream comes from a restored FILE record. A nonresident candidate uses mapped clusters that were free at acquisition. Free clusters can contain overwritten data. Logical coverage alone cannot establish ownership, deletion time or integrity before acquisition.
* The `reallocated` label means a referenced cluster is currently allocated. It is a conservative exclusion. CORE omits those bytes even if they happen to match the historical file. A partial stream has no whole-file digest. Its available pieces retain their original logical offsets and individual hashes. Sparse runs and the interval from initialized length to logical EOF contribute defined zeros. An unavailable interval never becomes a string of invented zeros.
* The `analysis_complete` status describes a finished run. Always inspect exclusions, partial records, unsupported streams and the directory index status. `original_content_verified` remains false. The source hashes before and after analysis establish consistency during the run. Compare them with a trusted prior baseline to establish source identity.

| Result | Meaning |
|---|---|
| `records.jsonl` | Inactive record metadata, original and restored record SHA-256, names, ancestry, live collisions and sequence numbers. `record_offset` is the first physical byte. Use the logical offset and MFT runs for fragmented records. |
| `streams.jsonl` | Inactive DATA streams and live named streams, including runlists, residence, VDL, logical ranges, current allocation and digests. The unnamed stream uses an empty name. |
| `objects/<sha256>` | Nonempty recovered data, available partial fragments, user alternate streams and complete structural PNG candidates. Identical contents share storage. Separate records and offsets remain distinct. Live system streams are inventoried without creating objects. |
| `slack.jsonl` and `slack.bin` | Live nonresident DATA from logical EOF to the end of its last physically backed cluster, including named streams. The ledger maps each source range to a packed offset, length and SHA-256. Preallocated clusters beyond that boundary, resident padding and directory slack are separate concepts. |
| `index.jsonl` | Structurally valid aligned entries after the used end of active NTFS directory index buffers, plus entries in intact inactive buffers. Compare current child state, both sequence checks and name correspondence. Copies can be current live entries. A hint never becomes a file or a deletion by itself. |
| `ranges.tsv` | One line per contiguous free range in physical order. The tab-separated fields are disk offset, byte length, SHA-256 and number of nonzero clusters. Padding bits and incomplete final clusters are excluded. |
| `hits.jsonl` | Overlapping literal matches, PNG candidates, invalid structures and partial candidates. Only a `png` result creates an object. The scanner checks critical chunk structure, ordering and CRCs. Pixel decoding and ownership require separate verification. |
| `exclusions.jsonl` and `manifest.json` | Skipped slack mappings, input identities, volume geometry, MFT and bitmap digests, counts, aggregate free-space digest and output integrity inventory. |

All physical offsets are zero-based bytes from the start of the evidence image. Logical offsets are relative to the specified stream. Each interval excludes its upper endpoint. Index entry digests cover bytes after update sequence restoration.

## Scope and failure behavior

The search term is an exact case-sensitive UTF-8 literal of 1 to 65,536 bytes. Search state crosses read boundaries and resets across allocated gaps. PNG is the supported contiguous carve type. A candidate is limited to 64 MiB. The scanner fails above 32 simultaneous candidates or one million findings. It does not reconstruct fragmented PNGs by guessing.

The reader supports plain resident, nonresident and sparse DATA. It reports encrypted, compressed, continuation or attribute-list dependent streams and streams over 256 MiB as unsupported for payload export. Fully sparse system streams such as the NTFS bad-cluster placeholder remain metadata only. Index processing supports complete, unambiguous index and bitmap attributes in linked live extension records. Index buffers smaller than clusters are reported as unsupported. Unmapped or ambiguous buffers, unsafe metadata sizes and torn structures can stop the run. Arbitrary remnants in resident index roots or discarded record padding are outside this scan.

Results are staged privately. The program refuses an existing destination, checks the source segment hashes again, then publishes the manifest last and verifies the output. On interruption, treat staging directories or incomplete destinations as untrusted. Resume with a new destination and check the original source against its baseline. A digest recorded independently from the completed command is required for later verification.

Run `cargo test --locked -p ffx-ewf --lib recovery::` for the self-contained regression cases.
