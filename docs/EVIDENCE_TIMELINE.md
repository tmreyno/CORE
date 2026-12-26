# Evidence timelines

The full and review builds expose a headless command for reconstructing evidence time. The Activity panel and project report wizard continue to describe examiner actions. Their dates answer a different question.

## Build a case-private index

Start with a verified E01 set. Keep the evidence on read-only storage. Use the NTFS volume name shown by the CORE filesystem browser. Choose a new output path on separate writable storage. The index contains original paths and potentially sensitive key names. Allow space for the index, temporary copies of recognized artifacts, SQLite sorting and any exports.

```sh
core-ffx --evidence-timeline build /evidence/case.E01 /Partition2_NTFS /case/derived/timeline.db
```

The command checks the ordered segment hashes before and after the scan. Compare the recorded segment hashes to the acquisition manifest. A stable scan by itself cannot establish that the input was acquired correctly. Save the printed SHA-256 of the closed database in your case notes. It binds exports to this exact build of the index.

## Select and correlate events

Use the 64 hexadecimal digits of the recorded index digest as `$DIGEST`. Output paths must be new. The examples use different extensions to select a summary, detailed observations or a CSV file.

```sh
core-ffx --evidence-timeline export timeline.db "$DIGEST" all.report.json
core-ffx --evidence-timeline export timeline.db "$DIGEST" visits.json \
  --kind firefox.visit --start 2023-08-02T00:00:00Z --end 2023-08-03T00:00:00Z
core-ffx --evidence-timeline export timeline.db "$DIGEST" window.csv \
  --anchor 1234 --radius-ms 60000 --zone America/Anchorage
```

Replace 1234 with an `event_id` from this index. The radius includes both endpoints and the anchor itself unless another filter excludes it. Other filters intersect the window. A radius of zero keeps all simultaneous observations. Signed `delta_ticks` are measured from the anchor in 100 ns units. A shared directory entry is a source relationship. A time-only neighbor establishes proximity. Neither establishes cause, common actor, intent or accurate clock synchronization.

The start is inclusive and the end exclusive. Supply RFC 3339 bounds with explicit offsets, including the correct side of a daylight-saving fold. The IANA zone affects presentation only. UTC and integer ticks determine ordering. Equal instants sort by event ID. Correlation windows stream all matches without a preview limit. JSON includes a summary and CSV includes row-level caveats. Import decimal tick fields as text to prevent spreadsheet rounding. Treat evidence text as untrusted when opening CSV files.

## Interpretation and limits

- Each indexed path identifies a live NTFS directory entry. The MFT number, sequence, parent, path and field identify its origin. The eight `ntfs.si.*` and `ntfs.fn.*` observations represent creation, content modification, access and metadata change on two distinct attributes. SI/FN differences and modification before creation are review indicators. Copying or restoring files can produce both.
- Registry last-write times belong to live keys. A shared key timestamp supplies no per-value change time. The locator includes the key cell offset. Pending hives are provisional. Registry transaction logs are excluded.
- EVTX creation and record write times are separate fields of one physical record. The locator includes the byte offset and record ID. Dirty chunks limit completeness. The reader does not carve deleted events.
- Browser events use known Chromium and Firefox schema fields. Inspect the source row and column locator. SQLite snapshot processing checks matched journals and WALs. Unsupported schemas, unavailable collations and missing fields appear in source caveats. Target fingerprints help comparisons without storing cookie values. Unmapped tables and planned expirations do not add activity.
- Inspect the `sources` table in a read-only SQLite reader to review caveats, including sources that produced no artifact observations. Index version 1 covers live entries reachable on one selected volume. It excludes deleted records, slack, named streams, reparse traversal and unrecognized artifact types. An event count measures observations. It cannot be interpreted as a count of human actions.

## Integrity and recovery

The CLI checks the supplied database digest before and after export. It rejects missing or altered input, unsupported filters and existing destinations. It publishes a completed file only after writing and synchronizing it. A hard process termination can leave private `.core-timeline-*` directories. Treat these as incomplete sensitive work, preserve them if incident review requires it, and rebuild from the original verified segments. Never promote an interrupted temporary file to a case index.
