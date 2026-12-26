// Catch stale lazy imports, test mocks and cycles through module indexes.
// TypeScript checks types separately. Only runtime static edges form a cycle.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { posix as path } from "node:path";
import { pathToFileURL } from "node:url";
import ts from "typescript";

export function inspectImports(files, read) {
  const graph = new Map();
  const problems = [];
  let mocks = 0;
  let lazy = 0;
  for (const file of files) {
    if (!/\.tsx?$/.test(file) || file.endsWith(".d.ts")) continue;
    const ast = ts.createSourceFile(file, read(file), ts.ScriptTarget.Latest);
    const edges = new Set();
    graph.set(file, edges);

    function add(spec, kind) {
      if (!spec || !ts.isStringLiteralLike(spec)) return;
      if (!/^(?:@|\.\.?)\//.test(spec.text)) return;
      const name = spec.text.split("?")[0];
      const base = name.startsWith("@/")
        ? "src/" + name.slice(2)
        : path.join(path.dirname(file), name).replace(/\/$/, "");
      const target = ["", ".ts", ".tsx", "/index.ts", "/index.tsx"]
        .map(suffix => base + suffix).find(item => files.has(item));
      if (!target) problems.push(`${file}: missing ${kind} target ${spec.text}`);
      else if (kind === "static") edges.add(target);
      if (kind === "mock") mocks++;
      if (kind === "lazy") lazy++;
    }

    function visit(node) {
      if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
        const bindings = node.importClause?.namedBindings ?? node.exportClause;
        const types = node.isTypeOnly || node.importClause?.isTypeOnly ||
          (!node.importClause?.name && bindings?.elements?.length && bindings.elements.every(e => e.isTypeOnly));
        add(node.moduleSpecifier, types ? "type" : "static");
      }
      if (ts.isCallExpression(node)) {
        const fn = node.expression;
        if (fn.kind === ts.SyntaxKind.ImportKeyword) add(node.arguments[0], "lazy");
        else if (ts.isPropertyAccessExpression(fn) && ts.isIdentifier(fn.expression) &&
          fn.expression.text === "vi" && /^(mock|unmock|doMock|doUnmock|importActual|importMock)$/.test(fn.name.text)) {
          add(node.arguments[0], "mock");
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(ast);
  }

  const stack = [];
  const visited = new Set();
  function walk(file) {
    const start = stack.indexOf(file);
    if (start >= 0) problems.push("Import cycle: " + [...stack.slice(start), file].join(" -> "));
    if (visited.has(file)) return;
    visited.add(file);
    stack.push(file);
    for (const next of graph.get(file) ?? []) walk(next);
    stack.pop();
  }
  for (const file of graph.keys()) walk(file);
  return { problems, mocks, lazy };
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const files = new Set(readdirSync("src", { recursive: true })
    .map(item => "src/" + item.replaceAll("\\", "/"))
    .filter(file => statSync(file).isFile()));
  for (const folder of ["docs/releases", "tests/fixtures/projects"]) {
    for (const file of readdirSync(folder)) files.add(folder + "/" + file);
  }
  const { problems, mocks, lazy } = inspectImports(files, file => readFileSync(file, "utf8"));
  console.log(`Local references: ${mocks} mocks, ${lazy} lazy imports and ${problems.length} problems`);
  for (const issue of problems) console.error(issue);
  if (problems.length) process.exitCode = 1;
}
