// Whether the line typed in ever vanishes: a video of typing, and the ink in
// the line on each of its frames.  node flicker.mjs [engine...]
import { spawnSync } from "node:child_process";
import { readFileSync, rmSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
const require = createRequire(process.env.PLAYWRIGHT_TEST + "/lib/node_modules/@playwright/test/package.json");
const pw = require("playwright-core");
const port = 8791, dir = new URL("./target/video", import.meta.url).pathname;
const site = new URL("./target/site", import.meta.url).pathname;
const server = spawn("python3", ["-I", "-m", "http.server", String(port), "--bind", "127.0.0.1", "-d", site], { stdio: "ignore" });
await new Promise((ok) => setTimeout(ok, 800));
const engines = process.argv.slice(2).length ? process.argv.slice(2) : ["chromium", "firefox", "webkit"];
for (const name of engines) {
  // Playwright's WebKit says it is a Mac's, whose command key is ⌘.
  const cmd = name === "webkit" ? "Meta" : "Control";
  rmSync(dir, { recursive: true, force: true });
  const b = await pw[name].launch();
  const size = { width: 1000, height: 300 };
  const cx = await b.newContext({ viewport: size, recordVideo: { dir, size } });
  const p = await cx.newPage();
  await p.goto(`http://127.0.0.1:${port}/?text=${encodeURIComponent("The quick brown fox jumps over.\n")}`);
  await p.waitForSelector(".piece"); await p.waitForTimeout(600);
  await p.keyboard.press("End");
  for (let i = 0; i < 4; i++) { for (const c of "abcdefghi jklmnop ") { await p.keyboard.type(c); await p.waitForTimeout(35); } await p.keyboard.press(`${cmd}+a`); await p.keyboard.type("The quick brown fox"); }
  await p.waitForTimeout(300);
  await cx.close(); await b.close();
  const file = `${dir}/${readdirSync(dir)[0]}`;
  // The line's first words, where the caret is not: columns 236-330.
  const raw = spawnSync("ffmpeg", ["-v", "error", "-i", file, "-vf", "crop=60:24:238:64,format=gray", "-f", "rawvideo", "-"], { maxBuffer: 1 << 30 }).stdout;
  const n = 60 * 24, ink = [];
  for (let i = 0; i + n <= raw.length; i += n) ink.push(raw.subarray(i, i + n).reduce((s, v) => s + (v < 140), 0));
  // From the first frame the document is on, the page having loaded.
  const white = ink.findIndex((v) => v === 0), last = ink.length;
  const first = ink.findIndex((v, i) => i > white && v > 20);
  const gone = ink.slice(first, last).filter((v) => v < 5).length;
  const at = ink.map((v, i) => [i, v]).filter(([i, v]) => i >= first && v < 5).map(([i]) => `${i - first}: ${ink.slice(i - 2, i + 3).join(" ")}`);
  if (at.length) console.log(name, "gone at", at.join("; "));
  console.log(name, "frames", last - first, "with the line gone", gone, "ink", "least", Math.min(...ink.slice(first)));
}
server.kill();
