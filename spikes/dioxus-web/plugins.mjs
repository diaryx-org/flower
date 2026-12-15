// Plugins fetched as they are asked for: node plugins.mjs (PLAYWRIGHT_TEST, as try.mjs).
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
const pw = createRequire(import.meta.url)(`${process.env.PLAYWRIGHT_TEST}/lib/node_modules/@playwright/test`);
const site = new URL("./target/site", import.meta.url).pathname;
const shots = new URL("./target/shots", import.meta.url).pathname;
mkdirSync(shots, { recursive: true });
const kinds = { html: "text/html", js: "text/javascript", wasm: "application/wasm", md: "text/plain", json: "application/json" };
// What is asked of the server, and how it answers a plugin: at once, after a while, or not.
let asked = [], gate = () => null;
const server = createServer(async (q, r) => {
  const path = new URL(q.url, "http://x").pathname.replace(/\/$/, "/index.html");
  const name = path.split("/").pop();
  if (path.startsWith("/pkg/plugins/") && name.endsWith(".js")) {
    asked.push(name.replace(".js", ""));
    const g = gate(name);
    if (g === "fail") { r.writeHead(503, { "Cache-Control": "no-store" }); return r.end(); }
    if (g) await new Promise((f) => setTimeout(f, g));
  }
  try { const b = await readFile(site + path); r.writeHead(200, { "Content-Type": kinds[path.split(".").pop()] ?? "font/otf" }); r.end(b); }
  catch { r.writeHead(404); r.end(); }
}).listen(0);
const port = server.address().port;
let bad = 0;
const check = (what, ok, more = "") => { if (!ok) bad++; console.log(ok ? "  ok  " : "  FAIL", what, more); };
const PROSE = "Only prose, and `code`.\n";
const DIAGRAM = "Above.\n\n```mermaid\ngraph TD\n  A[One] --> B[Two]\n  B --> C[Three]\n```\n\nBelow.\n";
const FORMULA = "The sum $x^2 + y$ and\n\n$$\n\\sum_{i=0}^n i\n$$\n\nbelow.\n";
const BROKEN = "Above.\n\n```mermaid\ngraph LR\n  A -->\n```\n\nBelow.\n";
for (const kind of (process.env.BROWSERS ?? "chromium firefox webkit").split(" ")) {
  console.log(kind);
  const browser = await pw[kind].launch();
  const open = async (text) => {
    asked = [];
    const page = await (await browser.newContext({ viewport: { width: 900, height: 700 } })).newPage();
    page.on("pageerror", (e) => check("no error", false, e.message));
    await page.goto(`http://127.0.0.1:${port}/?text=${encodeURIComponent(text)}`);
    await page.waitForSelector(".pages .piece", { timeout: 60000 });
    return page;
  };
  // A diagram is drawn as a picture inside its piece's own.
  const drawn = (p) => p.evaluate(() => [...document.querySelectorAll(".piece")].some((i) => decodeURIComponent(i.src).includes("<image") || (i.src.includes("base64,") && atob(i.src.split("base64,")[1]).includes("<image"))));
  const until = async (f, ms) => { const t = Date.now(); while (Date.now() - t < ms) { if (await f()) return Date.now() - t; await new Promise((ok) => setTimeout(ok, 50)); } return null; };
  const source = (p) => p.evaluate(() => flower.source());

  let p = await open(PROSE); await p.waitForTimeout(800);
  check("prose fetches no plugin", asked.length === 0, asked.join(" ")); await p.close();

  p = await open(DIAGRAM);
  check("a diagram is drawn", (await until(() => drawn(p), 8000)) !== null, asked.join(" "));
  await p.waitForTimeout(500); await p.screenshot({ path: `${shots}/${kind}-diagram.png` });
  check("by one plugin, fetched once", asked.join(" ") === "mermaid", asked.join(" ")); await p.close();

  p = await open(FORMULA); await p.waitForTimeout(1500);
  // Nothing draws formulas there yet: the editor, whose pictures they are, is under the pages.
  check("a formula fetches no plugin", asked.length === 0, asked.join(" ")); await p.close();

  p = await open(BROKEN); await p.waitForTimeout(1500);
  check("one that does not parse stays its code", !(await drawn(p)) && asked.join(" ") === "mermaid", asked.join(" ")); await p.close();

  gate = () => 3000;
  p = await open(DIAGRAM);
  check("the page does not wait for a slow one", !(await drawn(p)));
  await p.screenshot({ path: `${shots}/${kind}-diagram-coming.png` });
  const box = await p.locator(".piece").first().boundingBox();
  await p.mouse.click(box.x + 97, box.y + box.height / 2); await p.keyboard.type("Typed ");
  check("and typing goes on", (await source(p)).includes("Typed "), (await source(p)).slice(0, 20));
  check("and the diagram comes", (await until(() => drawn(p), 8000)) !== null); await p.close();

  let tries = 0; gate = () => (tries++ ? null : "fail");
  p = await open(DIAGRAM); await p.waitForTimeout(1000);
  check("one that fails leaves the code", !(await drawn(p)));
  check("and is tried again", (await until(() => drawn(p), 15000)) !== null, `${tries} tries`); await p.close();
  gate = () => null;
  await browser.close();
}
server.close();
process.exit(bad ? 1 : 0);
