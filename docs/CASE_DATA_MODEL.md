# Case data model

Open the **`.cffx` manifest** in CORE. Keep it together with its same-name
**`.ffxdb` database**. A manifest alone cannot restore custody records, audit
history or other changes held only in SQLite.

## Files in a desktop case

| Example | Purpose |
| --- | --- |
| `case.cffx` | [JSON project format v2](../src-tauri/src/project/mod.rs). Includes project identity, locations, sessions, review state, cached evidence, hash history, findings and report records. |
| `case.ffxdb` | [SQLite schema v20](../src-tauri/src/storage/project_db/types.rs). Receives writes between manifest saves. CORE derives this path by replacing the manifest extension, even when the optional `db_path` field is absent. |
| `case.ffxdb-wal`, `case.ffxdb-shm` | SQLite manages these files. The write-ahead log can contain committed changes that have yet to reach the main database. |
| `case.ffxdb-lock` | CORE holds an exclusive file lock while the case is open. The presence of the file alone does not indicate an active lock. |
| `case.ffxdb-index/` | [Tantivy evidence index](../src-tauri/src/search/mod.rs). The active index can also contain [recognized page data](../src-tauri/src/search/ocr.rs) under `recognition/pages.sqlite3`. |

Close the project before moving or backing up its files. Preserve the index
directory if recognized pages matter. Keep the original evidence and any
external outputs separately. **Save As** copies the project and its database
without copying the evidence, index or report and export files.

## Opening and identifying a project

1. The [manifest reader](../src-tauri/src/storage/project_file/mod.rs) resolves
   relative paths against the folder containing the manifest. For a missing or
   blank `project_id`, it derives a stable ID from the manifest bytes until the
   next save persists that ID.
2. The [window session](../src-tauri/src/storage/sessions/mod.rs) acquires the
   case lock and checks the expected project ID, save time and annotation
   generation when supplied. A changed manifest or a conflicting lock stops
   the open. Each window has its own database handle. Copies can retain the
   same project ID, so the workspace also tracks the path and session ID.
3. [Database initialization](../src-tauri/src/storage/project_db/database.rs)
   checks the `project_id` key in `schema_meta` before migration or recovery.
   It binds an unbound legacy database and rejects a different ID. If the
   database is missing but SQLite sidecars remain, CORE stops. Preserve those
   files for recovery.
4. An empty database gets a `pending_cffx_import` marker. The [initial import](../src-tauri/src/storage/project_db/migration.rs)
   clears it on completion so an interrupted import can retry. For an existing
   case, CORE reconciles moved evidence paths and recovers interrupted work
   before installing the handle.
5. The [project opener](../src/features/projects/state/projectOpen.ts) restores
   matching session closures, recovers annotations and seeds missing records
   before publishing the project and starting a new examiner session. An
   interrupted session gets no invented end time.

## Saving, copying and closing

- **First save** writes the manifest, then opens the sibling database. If the
  second step fails, CORE reports the failure and the manifest can still exist.
- **Save and autosave** use the [same snapshot path](../src/features/projects/state/projectSave.ts).
  CORE checks the active case and the digest of the original manifest to avoid
  overwriting an external change. It makes eligible paths relative, enforces a
  64 MiB JSON limit, writes and syncs a temporary file in the destination
  directory, then atomically replaces the manifest.
- **Save As** to a new path waits for pending database writes. The [native copy operation](../src-tauri/src/storage/sessions/save_as.rs)
  uses SQLite backup to include committed WAL changes. It saves the new
  manifest with the copied database filename and switches the window only
  after success. A new destination must be free of an existing manifest,
  database, SQLite sidecars and index directory.
- **Close** ends the session, drains pending writes, attempts a WAL checkpoint
  and closes the database. A write timeout stops the [close operation](../src/features/projects/state/useProjectIO.ts)
  so the user can retry.

## Annotation recovery

Each new [snapshot](../src/features/projects/state/projectSerialization.ts)
gets a `custom_data.annotation_generation` token. Older snapshots use
`saved_at` until their next save. CORE combines this value with `project_id`
to identify the snapshot that an edit belongs to.

[Bookmark, note and tag writes](../src-tauri/src/storage/project_db/bookmarks.rs)
create `annotation_recovery` on demand. It records the item kind and ID,
generation, deletion flag and supplemental labels or context. Edits during a
save can refer to both the current and pending generations so they survive
either save outcome.

On reopen, [annotation recovery](../src/features/projects/api/annotationRecovery.ts)
matches either generation, applies deletions and merges edits by ID. It builds
all three lists before replacing any of them. A recovery read error stops
loading before stale manifest data can repopulate the database. The separate
`annotations` table stores viewer findings.

## Interrupted exports and reports

A file on disk alone cannot establish successful completion. CORE records a
pending project report before publication and confirms it only after readback
and a successful history update. Preserve unconfirmed output and inspect it
independently before reuse. [Open-time recovery](../src-tauri/src/commands/project_db/mod.rs) applies the
following rules.

| Record | Recovery behavior |
| --- | --- |
| [Imaging](../src-tauri/src/storage/project_db/forensic.rs) | An `in_progress` E01, RAW, L01 or AFF4 job becomes `failed` with its manifest hash cleared when its recorded local process has exited. Unknown or remote owners remain unconfirmed. |
| [NTFS export](../src-tauri/src/commands/vfs/export_audit.rs) | A valid pending job with a matching ID and no live token is recorded as failed. Discovering an export manifest alone leaves verification unconfirmed. |
| [Search JSONL export](../src-tauri/src/search/export_history.rs) | In the review build, abandoned `in_progress` rows become `failed` and lose their manifest hash. Live operations are skipped. |
| [Report publication](../src-tauri/src/report/publication.rs) | In the review build, interrupted `pending` rows bearing the publication marker become `failed`. Recovery never opens or deletes the recorded output path. |

## Chain of custody and evidence collections

[Custody operations](../src-tauri/src/storage/project_db/forensic.rs)
use the database record ID. A report should wait for the project database
to acknowledge the operation before displaying the resulting state.

| Record status | Permitted operation |
| --- | --- |
| `draft` | Edit the draft, then lock it with the examiner identity and timestamp. |
| `locked` | Correct an allowed field by amendment. Record the previous value, replacement, initials, timestamp and any supplied reason. |
| `voided` | Keep the row and its audit history. Active item queries exclude it. |

The database records amendments in `coc_amendments` and actions in
`coc_audit_log`. The transfer history is stored separately in `coc_transfers`.
Use [the custody workflow tests](../src/features/reporting/components/report/wizard/__tests__/custodyWorkflow.test.tsx)
when changing the wizard or the order of these writes.

Each [collection](../src-tauri/src/storage/project_db/collections.rs) can
contain multiple collected items. An item may link to a known evidence file
and carry a source identity and hash snapshot of its own.
[Evidence matching](../src/features/collections/components/evidence-collection/evidenceMatching.ts)
compares entered device and acquisition details with evidence metadata.
Review conflicts before accepting changes to the collected item.

## Database tables and migrations

The [schema definitions](../src-tauri/src/storage/project_db/schema_tables.rs)
group case data as follows. SQLite internal tables and optional search indexes
are excluded from this list.

| Records | Tables |
| --- | --- |
| Identity and activity | `schema_meta`, `users`, `sessions`, `activity_log` |
| Evidence and analysis | `evidence_files`, `hashes`, `verifications`, `artifacts`, `source_analyses`, `annotations` |
| Findings | `bookmarks`, `notes`, `tags`, `tag_assignments` |
| Workspace and search | `tabs`, `ui_state`, `saved_searches`, `recent_searches`, `case_documents` |
| Publication history | `reports`, `export_history` |
| Processed data | `processed_databases`, `processed_db_integrity`, `processed_db_metrics`, `axiom_case_info`, `axiom_evidence_sources`, `axiom_search_results`, `artifact_categories` |
| Chain of custody | `coc_items`, `coc_transfers`, `coc_amendments`, `coc_audit_log` |
| Collection and forms | `evidence_collections`, `collected_items`, `evidence_data_alternatives`, `form_submissions` |

A hash belongs to an evidence file and can have multiple verification records.
[Custody operations](../src-tauri/src/storage/project_db/forensic.rs) allow
draft edits, record locks and require amendments for locked fields. Voiding an
item retains its history.

When FTS5 is available, [project record search](../src-tauri/src/storage/project_db/fts.rs)
uses `fts_notes`, `fts_bookmarks`, `fts_activity_log`, `fts_annotations`,
`fts_artifacts` and `fts_source_analyses`. Evidence content searches use the
separate Tantivy index.

The [migration runner](../src-tauri/src/storage/project_db/schema_migrations.rs)
reads the `schema_version` key in `schema_meta` and applies newer steps in order.
Manifest upgrades run in memory and persist on the next save. Database upgrades
run on open, so preserve a closed copy before upgrading an older case.

| Database versions | Changes |
| --- | --- |
| 1–10 | Core case records, processed data, exports, custody, collections, forms and evidence alternatives. |
| 11–12 | Removed the legacy `chain_of_custody`, `file_classifications`, `extraction_log`, `viewer_history` and `evidence_relationships` tables. Added packaging and storage fields. |
| 13–15 | Added normalized artifacts, source analyses and hash source identity. |
| 16–19 | Extended FTS5 to source analyses, artifacts and annotations. Added source-analysis text indicators. |
| 20 | Added source identity and hash snapshots to `collected_items`. |
