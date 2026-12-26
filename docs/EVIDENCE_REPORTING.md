# Evidence reports and custody records

CORE supports an examination report, a physical custody form and an optional package checked against CORE acquisition manifests. Keep output in a separate, private working directory. All examples below use the review build of `core-ffx`.

## Review the record first

Keep the report number, evidence identifier, originating acquisition identifier and physical exhibit tag distinct. A file name alone cannot distinguish two images in different directories. Compare the source references to the selected evidence before publication. Use the complete image segment names in manifest order. A segment checksum describes the stored container bytes. A logical digest describes the media stream inside that container.

The report wizard preserves finding IDs and carries supporting evidence into the native report. It shows a prior calculation separately from a digest stored with an image. A recorded comparison describes the supplied record. It does not indicate that CORE read the source again while rendering an ordinary report. An absent comparison remains unrecorded. A certification flag and a signature image are not proof of identity. CORE does not authenticate signatures in this workflow.

Use RFC 3339 dates with a numeric UTC offset or Z for timeline events, comparisons and transfers. Structured times render in UTC with fractional precision. Custody sheets also preserve original offset strings and as-recorded intake dates. Unknown original time zones should stay explicit in notes. Keep original time values, offsets and units in an event description when resolution matters.

Describe a search's eligible population, query, text limits and partial reads. Describe how each deleted record was classified, including reallocation, truncation and unavailable content. Identify whether an offset references a physical image byte, a file byte or a record. Limit event and attribution claims to what the underlying records establish.

## Publish a source-bound package

Use this command for a complete examination report with a verified CORE acquisition for each evidence item. It expects native `ForensicReport` JSON, as defined in [the Rust types](../src-tauri/src/report/types/mod.rs). The editable wizard JSON has a separate schema. The normal report wizard produces individual files. For a custody form use the dedicated command below.

Create a private source list. Obtain the manifest digest from a preserved project receipt or another independent record. A neighboring checksum alone is replaceable. This example uses a placeholder.

```json
[
  {
    "evidence_id": "EV-01",
    "manifest": "/evidence/disk.core-manifest.json",
    "sha256": "<trusted lowercase SHA-256 of the acquisition manifest>"
  }
]
```

The command checks these fields before publication.

| Report field | Required relation |
| --- | --- |
| `case_info.case_number` | Matches acquisition settings for every image |
| `examiner.name` | Identifies the examiner or explicitly names an automated test |
| `evidence_items[].evidence_id` | Unique ID present in the source list |
| `image_info` | Matching format, ordered file names, total logical byte count and segment count |
| `acquisition_hashes` and `verification_hashes` | One logical SHA-256 each. Use the manifest acquisition ID as `source_id`. Supply the stream hash and closed-image hash separately |
| `hash_records` | One SHA-256 per segment. Set `item` to the exact segment name, `source_id` to the acquisition ID and `source_ref.evidence_id` to the evidence ID |
| `findings[].supporting_evidence` | Nonempty list of existing evidence IDs |
| `timeline` | Each event has a source and an existing evidence ID |

Use a new destination. Keep the returned `manifest_sha256` outside the package with the case records.

```sh
core-ffx --evidence-report create examination.json sources.json /work/report-v1
core-ffx --evidence-report verify /work/report-v1 "$TRUSTED_REPORT_SHA256" sources.json
```

The command invokes the acquisition checker, including the sidecar pin, segment inventory, byte counts, SHA-256 values, pending status and sector accounting. It checks sources again after rendering. It publishes five files and writes `manifest.json` last. Verification requires an exact inventory, an independently supplied report manifest digest, matching source bindings and agreement between JSON and CSV. It reads the current segment bytes. It does not decode EWF or repeat the original hardware acquisition. Use an independent forensic reader for a fresh logical stream comparison.

The CSV represents native JSON without flattening or discarding nested metadata. Its columns are `section`, `index` and `record_json`. Decode the last column as JSON after RFC 4180 parsing. A nonnegative index is a list position, -1 denotes a scalar or object and -2 denotes an empty list. Strings retain their JSON quotes to prevent formula-like text becoming executable cells. Treat the structured files as the definitive machine-readable record. Check PDF, DOCX and HTML separately for readability, layout, fonts and omitted material. The package digest authenticates neither an examiner nor a narrative.

If generation is interrupted, preserve the incomplete directory for diagnosis. A partial directory has no usable completion receipt. Do not retry in that directory. Keep the original manifest digest and the rejected files if rechecking fails. Compare the stored report and source fingerprints independently before allowing use.

## Record and review custody

Use separate physical items for distinct tags and a stable ID for each transfer. Preserve the current case number, parties, times, purpose and location. Where a physical tag differs from the image ID, keep the tag in `evidence_id` and the image link in `source_evidence_id`. Do not infer ownership, storage dates, authorizations or signatures from intake. A software activity is not a physical handoff.

```sh
core-ffx --evidence-report form7 custody.json /work/custody-v1.pdf
```

Each item receives a separate sheet. Transfer continuations include both custody number and physical tag. The ledger records submissions, transfers, locks, amendments, voids and legacy evidence-link repairs. Review the associated audit rows as well as the current fields. Package publication and custody persistence can succeed independently. A publication failure must not be interpreted as undoing previously saved custody changes.

## Local regression checks

```sh
cargo test --locked -p core-ffx --lib -- report:: project_db:: commands::acquisition_manifest::
node_modules/.bin/vitest run src/features/reporting src/features/chain-of-custody src/features/bookmarks/components/bookmarks/Findings.test.tsx
node_modules/.bin/tsc --noEmit --pretty false
python3 scripts/check_evidence_reports.py target/debug/core-ffx
```

The last command takes a built review executable on Unix. It creates only disposable synthetic files and exercises acquisition binding, failure handling and tamper checks. It requires no evidence.
