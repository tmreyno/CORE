// Static IPC inventory for CORE. Run from the repository root after npm ci.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import ts from "typescript";

const snapshot = "tests/contracts/commands.json";

function* sources(dir, pattern) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory() && entry.name !== "__tests__") {
      yield* sources(path, pattern);
    } else if (entry.isFile() && pattern.test(entry.name)) {
      yield [path, readFileSync(path, "utf8")];
    }
  }
}

// Capture both registration lists and every command implementation, including
// the fallback functions compiled without ai-assistant. Ignore module paths.
function rustCommands(root, get) {
  const handlers = new Set();
  for (const [file, source] of sources(join(root, "src-tauri/src"), /\.rs$/)) {
    const code = source.replace(/\/\/[^\n]*/g, "");
    for (const match of code.matchAll(/tauri::generate_handler!\s*\[([^\]]*)\]/g)) {
      const owner = [...code.slice(0, match.index).matchAll(/\bfn\s+(\w+)\s*\(/g)].at(-1)?.[1];
      if (!["run_full", "run_acquire"].includes(owner) || handlers.has(owner)) {
        throw new Error(`${file}: unexpected registration in ${owner}`);
      }
      handlers.add(owner);
      for (const entry of match[1].split(",")) {
        const path = entry.trim();
        if (!path) continue;
        if (!/^(?:\w+::)*\w+$/.test(path)) throw new Error(`${file}: unsupported command path ${path}`);
        const command = get(path.split("::").at(-1));
        if (command.handlers.includes(owner)) throw new Error(`${file}: duplicate ${path} in ${owner}`);
        command.handlers.push(owner);
      }
    }
    // The codebase uses simple named functions without custom attribute flags.
    // Fail closed on syntax changes so a new renaming rule cannot go unnoticed.
    const attribute = /^\s*#\[(?:tauri::)?command\b/gm;
    for (const match of code.matchAll(attribute)) {
      const declaration = code.slice(match.index + match[0].length).match(
        /^\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\(\w+\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*(\([^{};]*)\{/
      );
      if (!declaration) throw new Error(`${file}: unsupported command declaration near ${match.index}`);
      const [, name, signature] = declaration;
      get(name).rust.push(signature.trim().replace(/\s+/g, " ").replace(/\( /g, "(").replace(/,? \)/g, ")"));
    }
  }
  if (handlers.size !== 2) throw new Error("Expected both run_full and run_acquire registrations");
}

function payloadKeys(payload) {
  if (!payload) return "()";
  if (!ts.isObjectLiteralExpression(payload)) return "(?)";
  return "(" + payload.properties.map(field => field.name?.text ?? "?").sort().join(", ") + ")";
}

function frontendCalls(root, get) {
  const wrappers = new Set(["invoke", "invokeCommand", "syncInvoke", "asyncInvoke"]);
  for (const [file, source] of sources(join(root, "src"), /\.tsx?$/)) {
    if (/\.(test|spec|d)\.tsx?$/.test(file) || !/invoke/i.test(source)) continue;
    const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest);
    function visit(node) {
      if (ts.isCallExpression(node)) {
        const fn = ts.isPropertyAccessExpression(node.expression) ? node.expression.name : node.expression;
        const [name, payload] = node.arguments;
        if (ts.isIdentifier(fn) && wrappers.has(fn.text) && name && ts.isStringLiteralLike(name)) {
          const keys = payloadKeys(payload);
          const calls = get(name.text).calls;
          if (!calls.includes(keys)) calls.push(keys);
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(ast);
  }
}

export function inventory(root = ".") {
  const rows = new Map();
  function get(name) {
    if (!rows.has(name)) rows.set(name, { handlers: [], rust: [], calls: [] });
    return rows.get(name);
  }
  rustCommands(root, get);
  frontendCalls(root, get);
  for (const [name, row] of rows) {
    for (const values of Object.values(row)) values.sort();
    if (row.handlers.length && !row.rust.length) throw new Error(`No Rust implementation for ${name}`);
  }
  return Object.fromEntries([...rows.keys()].sort().map(name => [name, rows.get(name)]));
}

export function changes(before, after) {
  return [...new Set([...Object.keys(before), ...Object.keys(after)])].filter(
    name => JSON.stringify(before[name]) !== JSON.stringify(after[name])
  );
}

function main() {
  const actual = inventory();
  if (process.argv[2] === "--print") {
    // One command per line for useful diffs during contract review.
    const lines = Object.entries(actual).map(([name, row]) => `  ${JSON.stringify(name)}: ${JSON.stringify(row)}`);
    console.log("{\n" + lines.join(",\n") + "\n}");
    return;
  }
  const expected = JSON.parse(readFileSync(snapshot, "utf8"));
  const delta = changes(expected, actual);
  for (const name of delta) {
    console.error(`${name}\n  expected: ${JSON.stringify(expected[name])}\n  observed: ${JSON.stringify(actual[name])}`);
  }
  const rows = Object.values(actual);
  for (const handler of ["run_full", "run_acquire"]) {
    console.log(`${handler}: ${rows.filter(row => row.handlers.includes(handler)).length} commands`);
  }
  console.log(`${rows.filter(row => row.calls.length).length} literal frontend command names, ${delta.length} contract changes`);
  if (delta.length) process.exitCode = 1;
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) main();
