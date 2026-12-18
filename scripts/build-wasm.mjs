#!/usr/bin/env node
// Builds the WASM engine (crates/worldwasm) and generates wasm-bindgen glue.
//
//   node scripts/build-wasm.mjs           → apps/ui/.wasm-pkg   (--target web, for the web build)
//   node scripts/build-wasm.mjs --node    → target/wasm-node    (--target nodejs, for parity tests)
//   add --dev for an unoptimised (debug) build
//
// Needs: rustup target add wasm32-unknown-unknown
//        cargo install wasm-bindgen-cli --version <same as the wasm-bindgen crate in Cargo.lock>
import { execFileSync } from "node:child_process";
import { readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const node = process.argv.includes("--node");
const dev = process.argv.includes("--dev");
const profile = dev ? "debug" : "release";
const outDir = node ? join(root, "target/wasm-node") : join(root, "apps/ui/.wasm-pkg");

const run = (cmd, args) => {
  console.log(`> ${cmd} ${args.join(" ")}`);
  execFileSync(cmd, args, { cwd: root, stdio: "inherit" });
};

const lock = readFileSync(join(root, "Cargo.lock"), "utf8");
const want = /name = "wasm-bindgen"\r?\nversion = "([^"]+)"/.exec(lock)?.[1];
let have = "";
try {
  have = execFileSync("wasm-bindgen", ["--version"], { encoding: "utf8" }).trim().split(" ")[1] ?? "";
} catch {
  /* missing */
}
if (have !== want) {
  console.error(`wasm-bindgen CLI ${have || "not found"}; need ${want}.\n  cargo install wasm-bindgen-cli --version ${want} --locked`);
  process.exit(1);
}

run("cargo", ["build", "-p", "terraforge-worldwasm", "--target", "wasm32-unknown-unknown", ...(dev ? [] : ["--release"])]);
rmSync(outDir, { recursive: true, force: true });
run("wasm-bindgen", [
  "--target",
  node ? "nodejs" : "web",
  "--no-typescript",
  "--out-dir",
  outDir,
  join(root, `target/wasm32-unknown-unknown/${profile}/worldwasm.wasm`),
]);
console.log(`WASM engine → ${outDir}`);
