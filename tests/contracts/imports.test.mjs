import assert from "node:assert/strict";
import test from "node:test";
import { inspectImports } from "../../scripts/validation/check-imports.mjs";

function inspect(child) {
  const files = {
    "src/feature/index.ts": 'export { panel } from "./panel";',
    "src/feature/panel.tsx": child,
  };
  return inspectImports(new Set(Object.keys(files)), file => files[file]);
}

test("type references and lazy edges do not establish runtime cycles", () => {
  assert.deepEqual(inspect('import type { Options } from "./index"; import("@/feature");').problems, []);
  assert.match(inspect('import { panel } from "@/feature";').problems[0], /cycle/);
});

test("missing lazy and mocked modules are reported independently", () => {
  const result = inspect('vi.mock("../missing"); import("./missing");');
  assert.equal(result.mocks, 1);
  assert.equal(result.lazy, 1);
  assert.equal(result.problems.length, 2);
});
