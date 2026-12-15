// The page, tried in Chromium, Firefox and WebKit through Playwright:
//   nix shell nixpkgs#playwright-test -c ./try.sh [chromium firefox webkit]
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join } from "node:path";
import { mkdirSync } from "node:fs";
const require = createRequire(process.env.PLAYWRIGHT_TEST + "/lib/node_modules/@playwright/test/package.json");
const pw = require("playwright-core");
const site = new URL("./target/site", import.meta.url).pathname;
const shots = new URL("./target/shots", import.meta.url).pathname;
mkdirSync(shots, { recursive: true });
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const server = createServer(async (q, r) => {
  const path = new URL(q.url, "http://x").pathname;
  try {
    const body = await readFile(join(site, path === "/" ? "index.html" : path));
    r.writeHead(200, { "content-type": types[extname(path === "/" ? "i.html" : path)] ?? "application/octet-stream" }).end(body);
  } catch { r.writeHead(404).end(); }
}).listen(0, "127.0.0.1");
await new Promise((ok) => server.on("listening", ok));
const url = `http://127.0.0.1:${server.address().port}/`;
let failed = 0;
const engines = process.argv.slice(2).length ? process.argv.slice(2) : ["chromium", "firefox", "webkit"];
for (const name of engines) {
  // Playwright's WebKit says it is a Mac's, whose command key is ⌘.
  const cmd = name === "webkit" ? "Meta" : "Control";
  const check = (what, ok, note = "") => { if (!ok) failed++; console.log(`${name.padEnd(9)} ${ok ? "ok  " : "FAIL"} ${what} ${note}`); };
  const browser = await pw[name].launch();
  const open = async (q) => {
    const page = await browser.newPage({ viewport: { width: 1000, height: 760 } });
    page.on("pageerror", (e) => check("no error", false, String(e).slice(0, 600)));
    page.on("console", (m) => m.type() === "error" && check("no console error", false, m.text().slice(0, 900)));
    await page.goto(url + q);
    await page.waitForSelector(".pages .piece", { timeout: 60000 });
    await page.waitForTimeout(400);
    return page;
  };
  const source = (p) => p.evaluate(() => flower.source());
  const sel = (p) => p.evaluate(() => [...flower.selection()]);
  const text = (t) => `?text=${encodeURIComponent(t)}`;
  try {
    let p = await open("");
    await p.screenshot({ path: `${shots}/${name}-reflow.png` });
    await p.getByRole("button", { name: "Pages" }).click();
    await p.waitForTimeout(1500);
    await p.screenshot({ path: `${shots}/${name}-pages.png` });
    await p.getByRole("button", { name: "Source" }).click();
    await p.waitForTimeout(1500);
    await p.screenshot({ path: `${shots}/${name}-source.png` });
    await p.close();

    const line = "The quick brown fox jumps over the lazy dog.";
    p = await open(text(`${line}\n\nA second paragraph.\n`));
    const box = await p.locator(".piece").first().boundingBox();
    const y = box.y + box.height / 2;
    // A click lands by Typst's glyphs; typing goes there.
    await p.mouse.click(box.x + 97, y);
    check("click at the start", (await sel(p))[0] === 0, JSON.stringify([await sel(p), box]));
    await p.keyboard.type("Well, ");
    check("typing", (await source(p)).startsWith("Well, The quick"), (await source(p)).slice(0, 30));
    await p.keyboard.press(`${cmd}+z`);
    check("undo", (await source(p)).startsWith("The quick"), (await source(p)).slice(0, 30));
    await p.waitForTimeout(700);
    await p.mouse.dblclick(box.x + 140, y);
    await p.waitForTimeout(50);
    let [a, b] = await sel(p);
    check("double click selects a word", (await source(p)).slice(a, b) === "quick", (await source(p)).slice(a, b));
    await p.getByRole("button", { name: "Bold" }).click();
    await p.waitForTimeout(200);
    check("the toolbar's Bold", (await source(p)).startsWith("The **quick** brown"), (await source(p)).slice(0, 24));
    await p.waitForTimeout(700);
    await p.mouse.move(box.x + 97, y); await p.mouse.down();
    await p.mouse.move(box.x + 180, y, { steps: 5 }); await p.mouse.move(box.x + 260, y, { steps: 5 });
    await p.mouse.up(); await p.waitForTimeout(100);
    [a, b] = await sel(p);
    check("drag selects", a === 0 && b > 15, `${a}..${b}`);
    await p.screenshot({ path: `${shots}/${name}-selected.png` });
    await p.keyboard.press("End"); await p.keyboard.press("Enter"); await p.keyboard.type("New one.");
    check("End, Return", (await source(p)).includes("dog.\n\nNew one."), JSON.stringify(await source(p)));
    const before = (await sel(p))[0];
    await p.keyboard.press("ArrowUp"); await p.waitForTimeout(50);
    check("ArrowUp by Typst's lines", (await sel(p))[0] < before);
    await p.keyboard.press(`${cmd}+a`); await p.keyboard.press("Control+x"); await p.waitForTimeout(100);
    check("cut", (await source(p)).trim() === "", JSON.stringify(await source(p)));
    await p.keyboard.press("Control+v"); await p.waitForTimeout(100);
    check("paste, its bold kept", (await source(p)).includes("**quick**"), JSON.stringify((await source(p)).slice(0, 40)));
    await p.waitForTimeout(700);
    // A right press: the menu the browser opens is the text field's, over
    // the selected word, and its Copy is the document's (WebKit refuses a
    // script's copy there, so only the menu's target is checked in it).
    await p.evaluate(() => addEventListener("contextmenu", (e) => (window.menu = [e.target.tagName, e.target.value, document.execCommand("copy")])));
    await p.evaluate(() => addEventListener("copy", (e) => (window.copied = e.clipboardData.getData("text/plain"))));
    await p.mouse.click(box.x + 97, y); await p.waitForTimeout(700);
    await p.mouse.dblclick(box.x + 140, y); await p.waitForTimeout(700);
    await p.mouse.click(box.x + 140, y, { button: "right" }); await p.waitForTimeout(100);
    const menu = await p.evaluate(() => [window.menu, window.copied]);
    check("the right press's menu is a text field's", menu[0]?.[0] === "TEXTAREA" && menu[0][1] === "quick" && (name === "webkit" || /quick/.test(menu[1])), JSON.stringify(menu));
    await p.mouse.move(box.x + 300, y + 60); await p.keyboard.press("End"); await p.keyboard.type("!"); await p.waitForTimeout(50);
    check("and typing goes on after it", (await source(p)).split("\n")[0].endsWith("!"), JSON.stringify((await source(p)).split("\n")[0]));
    await p.close();

    // A composition, through the engine's own input method (Chromium's only).
    if (name === "chromium") {
      p = await open(text("Say \n"));
      await p.keyboard.press("End");
      const cdp = await p.context().newCDPSession(p);
      for (const t of ["に", "にほ", "にほん"]) await cdp.send("Input.imeSetComposition", { text: t, selectionStart: t.length, selectionEnd: t.length });
      check("composing", (await source(p)).includes("にほん"), JSON.stringify(await source(p)));
      await cdp.send("Input.insertText", { text: "日本" }); await p.waitForTimeout(100);
      check("composed", (await source(p)).includes("日本") && !(await source(p)).includes("に"), JSON.stringify(await source(p)));
      await p.close();
    }

    // Typing: the time from a key to the frame its picture is in, and
    // whether a frame showed the line without its picture.
    for (const [what, q] of [["demo", ""], ["demo x10", "?long=10"]]) {
      p = await open(q);
      await p.waitForTimeout(what === "demo" ? 300 : 3000);
      const r = await p.evaluate(async () => {
        const area = document.querySelector("textarea");
        const frame = () => new Promise((ok) => requestAnimationFrame(ok));
        const srcs = () => new Map([...document.querySelectorAll(".piece")].map((i) => [i, i.src]));
        const times = [], key = []; let blank = 0, added = 0, nodes = 0;
        new MutationObserver((ms) => ms.forEach((m) => m.addedNodes.forEach((n) => n.className === "piece" && added++)))
          .observe(document.querySelector(".pages"), { childList: true, subtree: true });
        for (const c of "Typed into the page, a letter at a time, as a hand does it. ") {
          const was = srcs(), t0 = performance.now();
          area.dispatchEvent(new InputEvent("beforeinput", { data: c, inputType: "insertText", bubbles: true, cancelable: true }));
          key.push(performance.now() - t0);
          let changed = [];
          for (let i = 0; i < 400 && !changed.length; i++) {
            await frame();
            changed = [...document.querySelectorAll(".piece")].filter((n) => was.get(n) !== n.src);
          }
          // The bitmap of a changed `src` decoded: what the eye waits for.
          for (let i = 0; i < 100 && !changed.every((n) => n.complete); i++) { blank += changed.some((n) => n.naturalWidth === 0); await frame(); }
          await Promise.all(changed.map((n) => n.decode().catch(() => {})));
          times.push(performance.now() - t0);
          await new Promise((ok) => setTimeout(ok, 30));
        }
        nodes = document.querySelectorAll(".piece").length;
        const q = (xs, f) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length * f)].toFixed(1);
        return { p50: q(times, .5), p95: q(times, .95), keyP50: q(key, .5), blank, added, nodes };
      });
      check(`typing, ${what}`, true, JSON.stringify(r));
      await p.close();
    }
  } catch (e) { check("ran", false, String(e).slice(0, 500)); }
  await browser.close();
}
server.close();
process.exit(failed ? 1 : 0);
