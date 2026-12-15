// Fonts fetched as they are asked for: node fonts.mjs (PLAYWRIGHT_TEST, as try.mjs).
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
const pw = createRequire(import.meta.url)(`${process.env.PLAYWRIGHT_TEST}/lib/node_modules/@playwright/test`);
const site = new URL("./target/site", import.meta.url).pathname;
const kinds = { html: "text/html", js: "text/javascript", wasm: "application/wasm", md: "text/plain", json: "application/json" };
// What is asked of the server, and how it answers a font: at once, after a while, or not.
let asked = [], gate = () => null;
const server = createServer(async (q, r) => {
  const path = new URL(q.url, "http://x").pathname.replace(/\/$/, "/index.html");
  const name = path.split("/").pop();
  if (path.startsWith("/fonts/") && name !== "catalog.json") {
    // Not the stylesheet's own use of the same files, for the editor's text
    // under the pages, which a browser's cache answers.
    if (q.headers["sec-fetch-dest"] !== "font") asked.push(name);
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
const named = (a) => [...new Set(a)].sort().map((f) => f.replace(/\.(.tf|bin)$/, "")).join(" ");
for (const kind of (process.env.BROWSERS ?? "chromium firefox webkit").split(" ")) {
  console.log(kind);
  const browser = await pw[kind].launch();
  const open = async (text) => {
    asked = [];
    const page = await (await browser.newContext({ viewport: { width: 900, height: 600 } })).newPage();
    page.on("pageerror", (e) => check("no error", false, e.message));
    await page.goto(`http://127.0.0.1:${port}/?text=${encodeURIComponent(text)}`);
    return page;
  };
  const drawn = (page) => page.evaluate(() => [...document.querySelectorAll("img")].map((i) => i.src).filter((s) => s.startsWith("data:image/svg")).join("\n"));
  // Until the pages have not changed for a while.
  const settle = async (page, quiet = 700) => { let was, since = Date.now(); for (const end = Date.now() + 30000; Date.now() < end;) { const now = await drawn(page); if (now !== was) { was = now; since = Date.now(); } else if (now && Date.now() - since > quiet) return now; await page.waitForTimeout(40); } throw new Error("never settled"); };
  const type = async (page, text) => { await page.mouse.click(450, 300); await page.keyboard.press("End"); await page.keyboard.type(text); };

  const sourceColours = (page) => page.evaluate(() => new Set([...document.querySelectorAll(".row.source span")].filter((s) => /fn|main/.test(s.textContent) && !s.children.length).map((s) => getComputedStyle(s).color)).size);

  gate = () => null;
  let page = await open("Plain words.\n"); await settle(page);
  check("prose wants the body's face alone", named(asked) === "LibertinusSerif-Regular", named(asked));
  const cases = {
    "bold": ["Plain **words**.\n", "LibertinusSerif-Bold"],
    "italic": ["Plain *words*.\n", "LibertinusSerif-Italic"],
    "code": ["Plain `words`.\n", "DejaVuSansMono"],
    // twig-export draws no formulas yet; the symbols alone are in that font.
    "symbols": ["Plain \u{1d49c}.\n", "NewCMMath"],
  };
  // The grammars: for code in a language they know, once for Typst and the editor.
  for (const [what, text, wants] of [
    ["code in Rust", "```rust\nfn main() {}\n```\n", true],
    ["code in no language", "```\nfn main() {}\n```\n", false],
    ["a diagram", "```mermaid\ngraph TD\n  A --> B\n```\n", false],
  ]) {
    page = await open(text); await settle(page);
    const n = asked.filter((f) => f === "syntaxes.bin").length;
    check(`${what} fetches ${wants ? "the grammars, once" : "no grammars"}`, n === (wants ? 1 : 0), named(asked));
    // Typst's keyword, in its own colour.
    if (wants) {
      const inks = new Set([...(await drawn(page)).split("\n").map((u) => Buffer.from(u.split(",")[1], "base64").toString()).join("").matchAll(/fill="(#[0-9a-f]{6})"/g)].map((m) => m[1]));
      check("and is drawn in colours", inks.size > 2, [...inks].join(" "));
      await page.getByRole("button", { name: "Source" }).click(); await page.waitForTimeout(1200);
      const colours = await sourceColours(page);
      check("in Source too", colours > 1, `${colours} colours`);
      const text = await page.evaluate(() => [...document.querySelectorAll(".row.source .flow")].map((s) => s.textContent).join("\n"));
      check("the Source view has the text", text.includes("fn main() {}"), JSON.stringify(text));
    }
  }
  // Justified text: the Pages view's, in its language's patterns alone.
  page = await open("---\nlang: de\n---\n\n" + "Donaudampfschifffahrtsgesellschaft und Rechtsschutzversicherungsgesellschaften. ".repeat(6) + "\n"); await settle(page);
  await page.getByRole("button", { name: "Pages" }).click(); await page.waitForTimeout(1500);
  const patterns = asked.filter((f) => f.startsWith("hyphen-"));
  check("justified pages fetch one language's patterns, once", patterns.length === 1, named(patterns));
  const right = {};
  for (const [what, [text, font]] of Object.entries(cases)) {
    page = await open(text); right[what] = await settle(page);
    check(`${what} fetches its own`, named(asked).includes(font) && asked.length < 5 && new Set(asked).size === asked.length, named(asked));
  }
  // Typed, not opened with.
  page = await open("Plain words\n"); await settle(page); asked = [];
  await type(page, " "); await page.getByRole("button", { name: "Bold" }).click(); await page.keyboard.type("more"); await settle(page);
  check("bold typed fetches bold, once", named(asked) === "LibertinusSerif-Bold" && asked.length === 1, asked.join(" "));

  // Slow: typing goes on without it, and it is drawn when it comes.
  gate = (n) => (n.includes("Bold") ? 6000 : null);
  page = await open("Plain **words**.\n");
  const t = Date.now(); while (!(await drawn(page))) await page.waitForTimeout(30);
  const first = Date.now() - t, without = await drawn(page);
  check("a slow font holds the page two seconds, not six", first < 5000 && without !== right.bold, `${first} ms`);
  await type(page, " x"); await page.waitForTimeout(600);
  check("typing is drawn meanwhile", (await drawn(page)) !== without && (await page.evaluate(() => window.flower.source())).includes("x"));
  await page.keyboard.press("Backspace"); await page.keyboard.press("Backspace");
  const until = async (want, of = () => drawn(page)) => { const from = Date.now(); while (Date.now() - from < 20000 && (await of()) !== want) await page.waitForTimeout(50); return of(); };
  // Its first block: typing left an empty line under it.
  const block = async () => (await drawn(page)).split("\n")[0];
  check("and it is drawn in its own face at last", (await until(right.bold, block)) === right.bold, `${Date.now() - t} ms`);

  // Not to be had, and then it is.
  gate = (n) => (n.includes("Bold") ? "fail" : null);
  page = await open("Plain **words**.\n"); const lost = await settle(page);
  check("a font that fails is done without", lost !== right.bold, named(asked));
  gate = () => null;
  check("and drawn once it can be had", (await until(right.bold)) === right.bold);

  // Source: the editor's faces.
  page = await open("Plain words\n"); await settle(page); asked = [];
  await page.getByRole("button", { name: "Source" }).click(); await page.waitForTimeout(1000);
  check("Source fetches the editor's faces", asked.length >= 5, named(asked));

  // Source shown before its grammars are here.
  gate = (n) => (n === "syntaxes.bin" ? 6000 : null);
  page = await open("```rust\nfn main() {}\n```\n"); await settle(page);
  await page.getByRole("button", { name: "Source" }).click(); await page.waitForTimeout(1200);
  const plain = await sourceColours(page); let later = plain;
  for (const from = Date.now(); Date.now() - from < 10000 && later < 2;) { await page.waitForTimeout(100); later = await sourceColours(page); }
  check("Source is plain until the grammars come, then in colours", plain === 1 && later > 1, `${plain}, then ${later}`);
  await browser.close();
}
server.close(); console.log(bad ? `${bad} FAILED` : "all ok"); process.exit(bad ? 1 : 0);
