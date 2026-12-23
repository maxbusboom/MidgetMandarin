// Fails if any interface file outside src/platform/ reaches Tauri directly,
// or if the interface's command list differs from the Rust core's.
//
// The desktop and web versions share every screen (docs/desktop-and-web.md).
// That only holds while screens talk to the platform through src/platform/,
// so this runs before every build.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const src = join(root, "src");
const allowed = join(src, "platform") + sep;

// Static and dynamic imports of any Tauri package, and Tauri's window globals.
const forbidden = [/["']@tauri-apps\//, /\b__TAURI\w*__\b/];

function* sourceFiles(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* sourceFiles(path);
    else if (/\.(ts|tsx|js|jsx|mjs)$/.test(entry.name)) yield path;
  }
}

const problems = [];
for (const file of sourceFiles(src)) {
  if (file.startsWith(allowed)) continue;
  readFileSync(file, "utf8")
    .split("\n")
    .forEach((line, i) => {
      if (forbidden.some((re) => re.test(line))) problems.push(`${relative(root, file)}:${i + 1}: ${line.trim()}`);
    });
}

if (problems.length) {
  console.error("Tauri is used outside src/platform/. Go through `platform` from src/platform instead:\n");
  for (const p of problems) console.error("  " + p);
  process.exit(1);
}

// The interface's Command list must name exactly the commands the Rust core
// registers, so a command can't exist on one side only.
const lib = readFileSync(join(root, "src-tauri", "src", "lib.rs"), "utf8");
const handler = lib.match(/generate_handler!\[([\s\S]*?)\]/);
const types = readFileSync(join(src, "platform", "types.ts"), "utf8");
const union = types.match(/export type Command =([\s\S]*?);/);
if (!handler || !union) {
  console.error("Couldn't find generate_handler! in src-tauri/src/lib.rs or `type Command` in src/platform/types.ts.");
  process.exit(1);
}
const rust = new Set([...handler[1].matchAll(/(?:\w+::)*(\w+)\s*(?:,|$)/g)].map((m) => m[1]));
const ts = new Set([...union[1].matchAll(/"(\w+)"/g)].map((m) => m[1]));
const onlyRust = [...rust].filter((c) => !ts.has(c));
const onlyTs = [...ts].filter((c) => !rust.has(c));
if (onlyRust.length || onlyTs.length) {
  if (onlyRust.length) console.error(`Registered in lib.rs but missing from Command: ${onlyRust.join(", ")}`);
  if (onlyTs.length) console.error(`In Command but not registered in lib.rs: ${onlyTs.join(", ")}`);
  process.exit(1);
}

console.log(`Platform OK: Tauri is only used in src/platform/, and all ${rust.size} commands match lib.rs.`);
