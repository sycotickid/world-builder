#!/usr/bin/env node
// Native/WASM determinism parity (SPEC §4, M11).
//
// Runs the golden stage fingerprints inside the wasm32 build of the engine (Node,
// `wasm-bindgen --target nodejs`) and compares them with the natively blessed hashes in
// crates/worldcore/tests/golden/hashes.txt.
//
// Usage: node scripts/wasm-parity.mjs <pkg dir> [--cheap] [--seed <seed>]...
//   pkg dir: output of `wasm-bindgen --target nodejs` (default target/wasm-node)
//   --cheap: only mesh + noise-elevation (seconds instead of minutes)
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const cheap = args.includes("--cheap");
const seeds = [];
let pkg = join(root, "target/wasm-node");
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--seed") seeds.push(args[++i]);
  else if (!args[i].startsWith("--")) pkg = resolve(args[i]);
}

const golden = new Map();
for (const line of readFileSync(join(root, "crates/worldcore/tests/golden/hashes.txt"), "utf8").split(/\r?\n/)) {
  if (!line || line.startsWith("#")) continue;
  const [key, hash] = line.split(" ");
  golden.set(key, hash);
}
const allSeeds = [...new Set([...golden.keys()].map((k) => k.slice(0, k.lastIndexOf("/"))))];

// wasm-bindgen's nodejs target is CommonJS; the repo root package.json says "type": "module".
writeFileSync(join(pkg, "package.json"), '{"type":"commonjs"}\n');
const wasm = createRequire(import.meta.url)(join(pkg, "worldwasm.js"));
let compared = 0;
let mismatches = 0;
for (const seed of seeds.length ? seeds : allSeeds) {
  const t0 = performance.now();
  const stages = JSON.parse(wasm.golden_stages(seed, cheap));
  const ms = performance.now() - t0;
  for (const [stage, hash] of stages) {
    const key = `${seed}/${stage}`;
    const want = golden.get(key);
    if (want === undefined) {
      console.log(`  ?  ${key} ${hash} (not in hashes.txt)`);
      continue;
    }
    compared++;
    if (want !== hash) {
      mismatches++;
      console.log(`  ✗  ${key}: wasm ${hash} != native ${want}`);
    } else {
      console.log(`  ✓  ${key} ${hash}`);
    }
  }
  console.log(`  ${seed}: ${stages.length} stages in ${(ms / 1000).toFixed(1)} s`);
}
console.log(`\n${compared - mismatches}/${compared} stage hashes match (engine ${JSON.parse(wasm.engine_info()).engineVersion})`);
process.exit(mismatches || !compared ? 1 : 0);
