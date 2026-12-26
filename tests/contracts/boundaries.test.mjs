import assert from "node:assert/strict";
import test from "node:test";
import { violations } from "../../scripts/validation/check-boundaries.mjs";

const panel = "src/features/acquisition/components/Panel.tsx";
test("acquisition rejects review commands, lazy imports and aliases", () => {
  for (const code of [
    'import { searchQuery } from "@/features/search/api/search"',
    'const load = () => import("../../processed/components/ProcessedDetailPanel")',
    'export { ReportWizard as Wizard } from "@/components"',
  ]) assert.equal(violations(panel, code).length, 1);
  assert.deepEqual(violations(panel, 'import { start } from "../api/device"'), []);
});

test("only native adapters invoke commands and only the bridge imports invoke directly", () => {
  const api = "src/features/acquisition/api/device.ts";
  const direct = 'import { invoke as run } from "@tauri-apps/api/core"';
  const bridge = 'import { invoke } from "@/infrastructure/tauri/invoke"';
  assert.equal(violations(api, direct).length, 1);
  assert.equal(violations(panel, bridge).length, 1);
  assert.deepEqual(violations(api, bridge), []);
  assert.deepEqual(violations(panel, 'import { Channel } from "@tauri-apps/api/core"'), []);
});
