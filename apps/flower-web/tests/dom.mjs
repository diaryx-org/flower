// The app in a page the browser draws (`cargo xtask web --dom`), tried as a
// reader would: what it did is read off the page, its storage and its
// downloads, and nothing is asked of the wasm.
//
//   PLAYWRIGHT_TEST=… PLAYWRIGHT_BROWSERS_PATH=… node dom.mjs [chromium firefox webkit]
//
// where they are nixpkgs's `playwright-test` and `playwright-driver.browsers`.
// SHOTS=folder keeps a picture of each step.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
const pw = createRequire(import.meta.url)(`${process.env.PLAYWRIGHT_TEST}/lib/node_modules/@playwright/test`);
const site = new URL("..", import.meta.url).pathname;
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const kinds = { html: "text/html", js: "text/javascript", wasm: "application/wasm", json: "application/json", svg: "image/svg+xml" };
const server = createServer(async (q, r) => {
  const path = new URL(q.url, "http://x").pathname.replace(/\/$/, "/index.html");
  try { const b = await readFile(site + path); r.writeHead(200, { "Content-Type": kinds[path.split(".").pop()] ?? "application/octet-stream" }); r.end(b); }
  catch { r.writeHead(404); r.end(); }
}).listen(0, "127.0.0.1");
await new Promise((ok) => server.on("listening", ok));
const url = `http://127.0.0.1:${server.address().port}/`;
let bad = 0;
const engines = process.argv.slice(2).length ? process.argv.slice(2) : ["chromium", "firefox", "webkit"];
for (const name of engines) {
  const cmd = name === "webkit" ? "Meta" : "Control"; // Playwright's WebKit says it is a Mac's.
  const check = (what, ok, more = "") => { if (!ok) bad++; console.log(name.padEnd(9), ok ? "ok  " : "FAIL", what, ok ? "" : more); };
  const browser = await pw[name].launch();
  // A tab with `text` kept from the last visit as the file `file`.
  const open = async (text, file = "Untitled.md", how = {}) => {
    const context = await browser.newContext({ viewport: { width: 1000, height: 760 }, acceptDownloads: true, ...how });
    const page = await context.newPage();
    page.on("pageerror", (e) => check("no error", false, e.message.slice(0, 600)));
    page.on("console", (m) => { if (m.type() === "error" && !/404/.test(m.text())) check("no error said", false, m.text().slice(0, 600)); });
    // The file pickers Chromium alone has cannot be driven from here.
    await page.addInitScript(() => { delete window.showOpenFilePicker; delete window.showSaveFilePicker; });
    await page.addInitScript(([k, v]) => { if (!localStorage.getItem(k)) localStorage.setItem(k, v); }, ["flower:document", `${file}\n${text}`]);
    await page.goto(url);
    // The first of them in the page may be a window with nothing in it.
    await page.locator(".pages .piece, .flower-window .unit-root").filter({ visible: true }).first().waitFor({ timeout: 60000 });
    await page.waitForTimeout(700);
    return page;
  };
  // What the page keeps, once it has stopped changing.
  const kept = async (p) => { await p.waitForTimeout(900); const s = await p.evaluate(() => localStorage.getItem("flower:document")); return s.slice(s.indexOf("\n") + 1); };
  const shot = (p, what) => (shots ? p.screenshot({ path: `${shots}/${name}-${what}.png` }) : null);
  const press = (p, label) => p.getByRole("button", { name: label, exact: true }).first().click();
  const pick = async (p, menu, item) => { await press(p, menu); await p.waitForTimeout(250); await p.locator('[role^="menuitem"]').filter({ hasText: item }).first().click(); await p.waitForTimeout(300); };
  const step = async (what, f) => { try { await f(); } catch (e) { check(what, false, e.message.slice(0, 500)); } };
  const LINE = "The quick brown fox jumps over the lazy dog.";

  await step("writing", async () => {
    const p = await open(`${LINE}\n\nA second paragraph.\n`);
    const box = await p.locator(".piece").first().boundingBox();
    await p.mouse.click(box.x + box.width - 5, box.y + box.height / 2);
    await p.keyboard.press("End"); await p.keyboard.type(" And more.");
    check("typing", (await kept(p)).startsWith(`${LINE} And more.\n`), await kept(p));
    check("the title is starred", (await p.title()).startsWith("*"), await p.title());
    await p.keyboard.press(`${cmd}+a`); await press(p, "Bold");
    check("Bold, by the toolbar", (await kept(p)).startsWith("**"), await kept(p));
    await p.keyboard.press(`${cmd}+z`); await p.keyboard.press("ArrowRight"); await p.keyboard.press("Enter"); await p.keyboard.type("Last.");
    check("keys still go to the document after it", (await kept(p)).trimEnd().endsWith("Last."), await kept(p));
    await p.reload(); await p.waitForSelector(".pages .piece"); await p.waitForTimeout(500);
    check("a reload keeps it", (await kept(p)).trimEnd().endsWith("Last."), await kept(p));
    await p.context().close();
  });

  // Each letter's place as the browser set it, pressed: what is typed
  // there must go in front of it.
  await step("Source", async () => {
    const text = "# A heading\n\nPlain words with *emphasis*, **strength** and `code` in them, long enough a line to be wrapped by the column it is set in.\n";
    const p = await open(text);
    await press(p, "Source"); await p.waitForTimeout(1200); await shot(p, "source");
    check("the toolbar says Source", (await p.getByRole("button", { name: "Source", exact: true }).first().getAttribute("aria-pressed")) === "true");
    const spots = await p.evaluate(() => {
      const out = [];
      for (const flow of document.querySelectorAll(".row .line .flow")) {
        const walk = document.createTreeWalker(flow, NodeFilter.SHOW_TEXT);
        const line = [];
        for (let n; (n = walk.nextNode());) for (let i = 0; i < n.data.length; i++) {
          const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 1);
          const b = r.getBoundingClientRect();
          if (b.width > 1) line.push({ ch: n.data[i], x: b.left, w: b.width, y: (b.top + b.bottom) / 2, left: 0 });
        }
        line.forEach((s, i) => { s.before = line.slice(0, i).map((c) => c.ch).join("").slice(-6); s.after = line.slice(i, i + 6).map((c) => c.ch).join(""); });
        out.push(line);
      }
      return out;
    });
    let tried = 0, off = [];
    for (const line of spots) for (let i = 2; i < line.length - 1; i += 9) {
      const s = line[i];
      await p.mouse.click(s.x + s.w * 0.25, s.y); await p.waitForTimeout(40);
      const caret = await p.locator(".caret-in").first().boundingBox().catch(() => null);
      tried++;
      if (!caret || Math.abs(caret.x - s.x) > 2) off.push(`${s.before}|${s.after} ${caret ? (caret.x - s.x).toFixed(1) : "no caret"}`);
      await p.waitForTimeout(650); // Or the next is a double click.
    }
    check(`a press lands on its letter (${tried} tried)`, tried > 8 && !off.length, off.join("; "));
    const s = spots.flat().find((s) => s.after.startsWith("words"));
    await p.mouse.click(s.x + 1, s.y); await p.keyboard.type("X");
    check("and typing goes there", (await kept(p)).includes("Plain Xwords"), await kept(p));
    await p.context().close();
  });

  await step("menus and dialogs", async () => {
    const p = await open(`${LINE}\n`);
    await press(p, "File"); await p.waitForTimeout(300); await shot(p, "menu");
    await p.keyboard.press("Escape"); await p.waitForTimeout(300);
    await p.keyboard.press(`${cmd}+a`); await p.keyboard.press(`${cmd}+k`); await p.waitForTimeout(400); await shot(p, "link");
    await p.keyboard.type("https://example.com"); await p.keyboard.press("Enter");
    check("a link, by its dialog", (await kept(p)).includes("](https://example.com)"), await kept(p));
    const box = await p.locator(".piece").first().boundingBox();
    await p.mouse.click(box.x + 250, box.y + box.height / 2, { button: "right" }); await p.waitForTimeout(400); await shot(p, "context");
    check("the app's own menu on a right press", await p.locator('[role="menuitem"]').filter({ hasText: "Select All" }).first().isVisible());
    await p.keyboard.press("Escape"); await p.waitForTimeout(300);
    await pick(p, "File", "Settings"); await p.waitForTimeout(400); await shot(p, "settings");
    await p.getByText("Dark", { exact: true }).click(); await p.waitForTimeout(800);
    await p.mouse.click(20, 700); await p.waitForTimeout(800); await shot(p, "dark");
    check("Settings closes by a press beside it", (await p.locator(".prefs").count()) === 0);
    const bg = await p.evaluate(() => getComputedStyle(document.querySelector(".toolbar")).backgroundColor);
    check("and the app is dark", Math.max(...bg.match(/\d+/g).slice(0, 3).map(Number)) < 100, bg);
    await p.keyboard.press("End"); await p.keyboard.type("!");
    check("and the keys are the document's again", (await kept(p)).includes("!"), await kept(p));
    await p.context().close();
  });

  await step("files", async () => {
    const p = await open(`${LINE}\n`);
    let [chooser] = await Promise.all([p.waitForEvent("filechooser"), pick(p, "File", "Open…")]);
    await chooser.setFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# Opened\n\nFrom a file.\n") });
    await p.waitForTimeout(1500); await shot(p, "opened");
    check("a file opens", (await kept(p)).startsWith("# Opened") && (await p.title()).startsWith("notes.md"), await p.title());
    check("in place of the one before it", (await p.locator(".flower-window").count()) === 1);
    const last = await p.locator(".piece").last().boundingBox(); await p.mouse.click(last.x + 200, last.y + last.height / 2); await p.keyboard.press("End"); await p.keyboard.type(" Edited."); await p.waitForTimeout(300);
    let [down] = await Promise.all([p.waitForEvent("download"), p.keyboard.press(`${cmd}+s`)]);
    const saved = await readFile(await down.path(), "utf8");
    check("Save downloads it, as edited", down.suggestedFilename() === "notes.md" && saved.includes("From a file. Edited."), saved);
    await p.waitForTimeout(500);
    check("and it is clean", !(await p.title()).startsWith("*"), await p.title());
    [down] = await Promise.all([p.waitForEvent("download", { timeout: 60000 }), pick(p, "File", "Export as PDF")]);
    const pdf = await readFile(await down.path());
    check("a PDF", pdf.subarray(0, 5).toString() === "%PDF-" && pdf.length > 3000, `${pdf.length}`);
    // A picture, dropped.
    await p.evaluate(() => {
      const d = new DataTransfer();
      d.items.add(new File(['<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="80" height="40" fill="red"/></svg>'], "red.svg", { type: "image/svg+xml" }));
      const at = document.querySelector(".pages .piece");
      at.dispatchEvent(new DragEvent("drop", { dataTransfer: d, bubbles: true, cancelable: true, clientX: 400, clientY: 300 }));
    });
    check("a picture dropped goes in", (await kept(p)).includes("(red.svg)"), await kept(p)); await shot(p, "picture");
    await p.context().close();
  });

  await step("a data file", async () => {
    const p = await open('title = "Flower"\ncount = 3\n\n[window]\nwide = true\n', "config.toml");
    await p.waitForTimeout(500); await shot(p, "data");
    check("it is shown as a page", await p.getByText("count", { exact: false }).first().isVisible());
    await p.locator('[role="switch"]').first().click(); await p.waitForTimeout(300);
    check("a switch edits it", (await kept(p)).includes("wide = false"), await kept(p));
    await p.context().close();
  });

  if (name !== "firefox") await step("a finger", async () => { // Firefox has no touch here.
    const p = await open(Array(30).fill(LINE).join("\n\n"), "Untitled.md", { hasTouch: true, viewport: { width: 420, height: 760 } });
    await shot(p, "touch");
    const box = await p.locator(".piece").nth(1).boundingBox();
    await p.touchscreen.tap(box.x + 120, box.y + box.height / 2); await p.waitForTimeout(500);
    await p.keyboard.type("Q");
    check("a tap puts the caret there", /[a-z ]Q[a-z ]/.test(await kept(p)), (await kept(p)).slice(0, 120));
    if (name === "chromium") {
      const cdp = await p.context().newCDPSession(p);
      const top = () => p.evaluate(() => document.querySelector(".pages .piece").getBoundingClientRect().top);
      const was = await top();
      const touch = (type, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: y === null ? [] : [{ x: 200, y }] });
      await touch("touchStart", 600); for (let y = 590; y >= 300; y -= 10) { await touch("touchMove", y); await p.waitForTimeout(8); }
      const held = await top(); await touch("touchEnd", null); await p.waitForTimeout(900);
      check("a finger scrolls the pages", was - held > 200 || Number.isNaN(held), `${was} ${held}`);
      check("and they glide on", (await top()) < held - 5);
    }
    await p.context().close();
  });
  await browser.close();
}
server.close();
console.log(bad ? `${bad} failed` : "all ok");
process.exit(bad ? 1 : 0);
