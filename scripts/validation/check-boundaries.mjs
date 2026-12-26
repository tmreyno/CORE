// Check real module references, including lazy imports and named re-exports.
// This is a direct dependency check. The reduced Rust builds are tested separately.
import { readdirSync, readFileSync } from "node:fs";
import { posix as path } from "node:path";
import { pathToFileURL } from "node:url";
import ts from "typescript";

const bridge = "src/infrastructure/tauri/invoke";
const api = /\/api\//;
const review = /^src\/features\/(search|deduplication|processed|reporting)\/|\/use(ProjectComparison|ProjectRecovery|ProjectTemplates|WorkspaceProfiles|ActivityTimeline)$|\/projectMerge$/;
const reviewNames = /^(SearchPanel|SearchFilter|DedupPanel|ProcessedDb|ReportWizard|WorkspaceProfile)/;

export function violations(file, text) {
  const failures = [];
  const acquire = file.startsWith("src/features/acquisition/");
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest);
  function visit(node) {
    const declaration = ts.isImportDeclaration(node) || ts.isExportDeclaration(node);
    const dynamic = ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword;
    const spec = declaration ? node.moduleSpecifier : dynamic ? node.arguments[0] : null;
    if (spec && ts.isStringLiteralLike(spec)) {
      const target = (spec.text.startsWith(".")
        ? path.join(path.dirname(file), spec.text)
        : spec.text.replace(/^@\//, "src/")).replace(/\.tsx?$/, "");
      const bindings = node.importClause?.namedBindings ?? node.exportClause;
      const names = bindings?.elements?.map(e => (e.propertyName ?? e.name).text) ?? [];
      const fail = reason => failures.push(
        file + ":" + (source.getLineAndCharacterOfPosition(spec.pos).line + 1) + " " + reason + " " + spec.text
      );
      if (target === "@tauri-apps/api/core" && file !== bridge + ".ts" &&
          (dynamic || !bindings?.elements || names.includes("invoke"))) fail("use the native bridge for");
      if (target === bridge && !api.test(file)) fail("move this call to a feature API before importing");
      if (acquire && (review.test(target) || names.some(n => reviewNames.test(n)))) fail("review-only dependency");
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
  return failures;
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  let checked = 0;
  let acquisition = 0;
  for (const item of readdirSync("src", { recursive: true })) {
    const file = "src/" + item.replaceAll("\\", "/");
    if (!/\.tsx?$/.test(file) || /\/__tests__\/|\.(test|spec|d)\.tsx?$/.test(file)) continue;
    const text = readFileSync(file, "utf8");
    if (file.startsWith("src/features/acquisition/")) acquisition++;
    else if (!text.includes("tauri/") && !text.includes("@tauri-apps/api/core")) continue;
    checked++;
    for (const failure of violations(file, text)) {
      console.error(failure);
      process.exitCode = 1;
    }
  }
  if (!acquisition) throw new Error("Acquisition source directory was empty or moved");
  console.log(`Checked ${checked} native and acquisition modules, including ${acquisition} acquisition modules.`);
}
