import { readFileSync, writeFileSync } from "node:fs";

const root = new URL("..", import.meta.url);
const { version } = JSON.parse(readFileSync(new URL("package.json", root), "utf8"));

function rewrite(file, pattern) {
  const url = new URL(file, root);
  const text = readFileSync(url, "utf8");
  const next = text.replace(pattern, `$1"${version}"`);
  if (next === text && !text.includes(`"${version}"`)) {
    throw new Error(`Could not find the vitrine version in ${file}`);
  }
  writeFileSync(url, next);
}

rewrite("src-tauri/Cargo.toml", /^(\[package\][^[]*?\r?\nversion = )"[^"]*"/m);
rewrite("src-tauri/Cargo.lock", /(\r?\nname = "vitrine"\r?\nversion = )"[^"]*"/);
console.log(`Vitrine version set to ${version}`);
