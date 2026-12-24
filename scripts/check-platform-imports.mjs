// Fails if any interface file outside src/platform/ reaches Tauri directly,
// or if the engine crate depends on Tauri or the OS keychain.
//
// That the interface and the shells agree on the commands needs no check
// here: all three are generated from engine/src/commands.rs (phase 3).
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

// The engine crate must stay free of any shell: no Tauri, and no OS keychain
// (the desktop shell supplies that through engine::Secrets).
const engineProblems = [];
const engineManifest = readFileSync(join(root, "engine", "Cargo.toml"), "utf8");
engineManifest.split("\n").forEach((line, i) => {
  if (/^\s*(tauri[\w-]*|keyring)\s*=/.test(line)) engineProblems.push(`engine/Cargo.toml:${i + 1}: ${line.trim()}`);
});
function* rustFiles(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* rustFiles(path);
    else if (entry.name.endsWith(".rs")) yield path;
  }
}
for (const file of rustFiles(join(root, "engine", "src"))) {
  readFileSync(file, "utf8")
    .split("\n")
    .forEach((line, i) => {
      if (/\b(tauri|keyring)::/.test(line)) engineProblems.push(`${relative(root, file)}:${i + 1}: ${line.trim()}`);
    });
}
if (engineProblems.length) {
  console.error("The engine must not depend on Tauri or the OS keychain. Move this into src-tauri:\n");
  for (const p of engineProblems) console.error("  " + p);
  process.exit(1);
}

console.log("Platform OK: Tauri is only used in src/platform/ and src-tauri/; the engine is shell-free.");
