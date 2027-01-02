// End-to-end check of high-detail areas in the web build: makes a draft world, presses
// "Generate high detail for this area" on the zoomed-out view, and waits until the area is ready.
//
// `pnpm web:build && pnpm test:e2e` (needs Playwright with Chromium; `PLAYWRIGHT=<path>` names
// an installation outside the workspace, `SHOTS=<directory>` keeps screenshots).
import { spawn } from "node:child_process";
import { createRequire } from "node:module";
import { join } from "node:path";

const PORT = 4188;
const MINUTE = 60_000;
const ADDRESS = `http://localhost:${PORT}/`;

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? "playwright");

const started = Date.now();
const say = (text) => console.log(`${Math.round((Date.now() - started) / 1000)} s: ${text.replace(/\s+/g, " ")}`);

function stop(server) {
  if (server.exitCode === null) process.kill(-server.pid);
}

async function serve() {
  if (await fetch(ADDRESS).catch(() => null)) throw new Error(`Another program already answers at ${ADDRESS}; stop it first.`);
  const server = spawn("pnpm", ["--filter", "@terraforge/ui", "exec", "vite", "preview", "--mode", "web", "--port", String(PORT), "--strictPort"], { stdio: ["ignore", "ignore", "inherit"], detached: true });
  for (let attempt = 0; attempt < 120 && server.exitCode === null; attempt++) {
    const answer = await fetch(ADDRESS).catch(() => null);
    if (answer?.ok) return server;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  stop(server);
  throw new Error("The web build is not served; run `pnpm web:build` first.");
}

async function shot(page, name) {
  if (!process.env.SHOTS) return;
  await page.locator(".region-detail .region-actions, .region-export").last().scrollIntoViewIfNeeded().catch(() => undefined);
  await page.screenshot({ path: join(process.env.SHOTS, `${name}.png`) });
}

async function expectText(locator, pattern, timeout) {
  const end = Date.now() + timeout;
  let text = "";
  while (Date.now() < end) {
    text = await locator.innerText().catch(() => "");
    if (pattern.test(text)) return text;
    if (/failed|too full/i.test(text)) break;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  throw new Error(`Expected ${pattern} in: ${text}`);
}

async function run(page) {
  await page.goto(ADDRESS);
  await page.locator(".setup").getByText(/Quality$/).first().click();
  await page.locator("li", { hasText: "41k cells" }).click();
  await page.getByRole("button", { name: "Create & run history" }).click();
  const finish = page.getByRole("button", { name: /^finish/i }).first();
  await finish.waitFor({ timeout: 5 * MINUTE });
  while (!(await finish.isEnabled())) await page.waitForTimeout(500);
  await finish.click();
  await page.getByText("Detailed mountains (erosion)").waitFor({ timeout: 10 * MINUTE });
  say("The draft world is finished.");

  const areas = page.locator(".region-detail");
  await page.getByRole("button", { name: "Generate high detail for this area" }).click();
  const plan = await expectText(areas.locator(".region-candidate"), /patches to solve/, MINUTE);
  say(`Plan: ${plan}`);
  await shot(page, "plan");
  await page.getByLabel(/^4 km:/).check();
  await page.getByRole("button", { name: "Generate", exact: true }).click();
  await expectText(areas, /Solving \d+\/\d+|High detail ready/, MINUTE);
  await shot(page, "solving");

  const list = areas.locator(".region-list");
  await page.getByRole("button", { name: "Pause" }).click();
  await expectText(list, /Paused \d+\/\d+ · 4 km/, MINUTE);
  await page.getByRole("button", { name: "Resume" }).click();
  say(`Ready: ${await expectText(list, /High detail ready · 4 km/, 90 * MINUTE)}`);
  await shot(page, "ready");

  await page.getByRole("button", { name: /^Export (this area|the part)/ }).first().click();
  await page.getByText(/whole image: 4 km detail erosion/).waitFor({ timeout: MINUTE });
  say("The export is set up for the area.");
  await shot(page, "export");
}

const server = await serve();
const browser = await chromium.launch({ args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await run(page);
  if (errors.length) throw new Error(`The page reported errors: ${errors.join("; ")}`);
  say("Passed.");
} finally {
  await browser.close();
  stop(server);
}
