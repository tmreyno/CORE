import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { changes, inventory } from "../../scripts/validation/check-commands.mjs";

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), "core-contracts-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, "src-tauri/src"), { recursive: true });
  mkdirSync(join(root, "src"));
  const rust = join(root, "src-tauri/src/lib.rs");
  const ui = join(root, "src/search.tsx");
  const declarations = `
    #[tauri::command]
    pub async fn query(window: tauri::Window, file_id: String) -> Result<u64, String> {}
    #[command]
    pub fn status() -> bool {}
    fn run_full() { tauri::generate_handler![search::query, status,] }
    pub fn run_acquire() { tauri::generate_handler![status] }
  `;
  writeFileSync(rust, declarations);
  writeFileSync(ui, 'invoke<Result<File, Error>>("query", { fileId: id }); syncInvoke("status", {});');
  return { root, rust, ui, declarations };
}

test("moving handlers and wrapping native calls preserves the contract", t => {
  const { root, rust, ui, declarations } = fixture(t);
  const before = inventory(root);
  assert.deepEqual(before.query, {
    handlers: ["run_full"],
    rust: ["(window: tauri::Window, file_id: String) -> Result<u64, String>"],
    calls: ["(fileId)"],
  });
  assert.deepEqual(before.status.handlers, ["run_acquire", "run_full"]);
  assert.deepEqual(before.status.calls, ["()"]);
  writeFileSync(rust, declarations.replace("search::query", "commands::query"));
  renameSync(rust, join(root, "src-tauri/src/app.rs"));
  writeFileSync(ui, 'invokeCommand("query", { fileId }); asyncInvoke("status");');
  writeFileSync(join(root, "src/search.test.ts"), 'invoke("test_only");');
  assert.deepEqual(changes(before, inventory(root)), []);
});

test("edition, signature, and payload drift are identified separately", t => {
  const { root, rust, ui, declarations } = fixture(t);
  const before = inventory(root);
  writeFileSync(rust, declarations.replace("[status]", "[status, query]"));
  assert.deepEqual(changes(before, inventory(root)), ["query"]);
  writeFileSync(rust, declarations.replace("file_id: String", "id: u64"));
  assert.deepEqual(changes(before, inventory(root)), ["query"]);
  writeFileSync(rust, declarations);
  writeFileSync(ui, 'invoke("query", { id }); invoke("status"); invoke("new_operation");');
  assert.deepEqual(changes(before, inventory(root)), ["query", "new_operation"]);
});

test("malformed registration and unsupported renames cannot silently disappear", t => {
  const { root, rust, declarations } = fixture(t);
  writeFileSync(rust, declarations.replace("[status]", "[status, status]"));
  assert.throws(() => inventory(root), /duplicate status/);
  writeFileSync(rust, declarations.replace("[status]", "[missing]"));
  assert.throws(() => inventory(root), /No Rust implementation for missing/);
  writeFileSync(rust, declarations.replace("#[command]", '#[command(rename_all = "snake_case")]'));
  assert.throws(() => inventory(root), /unsupported command declaration/);
});
