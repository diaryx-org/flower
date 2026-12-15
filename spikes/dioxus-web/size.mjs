// Where the wasm's bytes are: node size.mjs [raw.wasm]
// Reads the linker's output, which still has its names, before wasm-bindgen.
import { readFileSync } from "node:fs";
const file = process.argv[2] ?? new URL("./target/wasm32-unknown-unknown/web/flower-dom.wasm", import.meta.url).pathname;
const b = readFileSync(file); let at = 8;
const leb = () => { let v = 0, s = 0, x; do { x = b[at++]; v += (x & 127) * 2 ** s; s += 7; } while (x & 128); return v; };
const MB = (n) => (n / 1e6).toFixed(2).padStart(7);
const bodies = [], names = new Map(), sections = {}, segs = []; let imports = 0;
while (at < b.length) {
  const id = b[at++], len = leb(), end = at + len; let label = ["custom","type","import","function","table","memory","global","export","start","element","code","data","datacount"][id];
  if (id === 2) { let n = leb(); while (n--) { at += leb(); at += leb(); const k = b[at++]; if (k === 0) { leb(); imports++; } else if (k === 1) { at++; const f = leb(); leb(); if (f & 1) leb(); } else if (k === 2) { const f = leb(); leb(); if (f & 1) leb(); } else at += 2; } }
  if (id === 10) { let n = leb(); while (n--) { const l = leb(); bodies.push(l); at += l; } }
  if (id === 11) { let n = leb(); while (n--) { const f = leb(); if (f !== 1) { while (b[at] !== 0x0b) { at++; leb(); } at++; } const l = leb(); segs.push([at, l]); at += l; } }
  if (id === 0) { const l = leb(); const nm = b.toString("utf8", at, at + l); at += l; label = "custom " + nm;
    if (nm === "name") while (at < end) { const t = b[at++], e = leb(), stop = at + e; if (t === 1) { let n = leb(); while (n--) { const i = leb(), l = leb(); names.set(i, b.toString("utf8", at, at + l)); at += l; } } at = stop; } }
  sections[label] = (sections[label] ?? 0) + len; at = end;
}
for (const [k, v] of Object.entries(sections)) if (v > 1e4) console.log(MB(v), k);
const plain = new Set(["core", "alloc", "std", "hashbrown"]);
// The first crate a v0 symbol names that is not std's: whose code it is, near enough.
const crate = (n = "") => [...n.matchAll(/C(?:s[0-9A-Za-z]*_)?([0-9]+)_?([a-z_][a-z0-9_]*)/g)].map((m) => m[2].slice(0, +m[1])).find((x) => !plain.has(x)) ?? "(std, C)";
const by = new Map(); bodies.forEach((l, i) => { const c = crate(names.get(i + imports)); by.set(c, (by.get(c) ?? 0) + l); });
console.log("\ncode, by crate"); for (const [c, v] of [...by].sort((x, y) => y[1] - x[1]).slice(0, 20)) console.log(MB(v), c);
console.log("\nbiggest functions"); bodies.map((l, i) => [l, names.get(i + imports)]).sort((x, y) => y[0] - x[0]).slice(0, 15).forEach(([l, n]) => console.log(MB(l), (n ?? "?").slice(0, 110)));
console.log("\ndata segments", segs.length); segs.sort((x, y) => y[1] - x[1]).slice(0, 6).forEach(([, l]) => console.log(MB(l)));
// Fonts in the data: an sfnt header whose tables lie inside.
const faces = []; for (const [s, l] of segs) for (let i = s; i < s + l - 12; i++) { const t = b.readUInt32BE(i); if (t !== 0x00010000 && t !== 0x4f54544f) continue; const n = b.readUInt16BE(i + 4); if (n < 6 || n > 40 || i + 12 + n * 16 > b.length) continue; let e = 0, ok = true, name = 0; for (let k = 0; k < n && ok; k++) { const r = i + 12 + k * 16; ok = /^[\x20-\x7e]{4}$/.test(b.toString("latin1", r, r + 4)); const o = b.readUInt32BE(r + 8), z = b.readUInt32BE(r + 12); if (b.toString("latin1", r, r + 4) === "name") name = i + o; e = Math.max(e, o + z); } if (!ok || e > l) continue;
  let title = "?"; const c = b.readUInt16BE(name + 2), so = name + b.readUInt16BE(name + 4); for (let k = 0; k < c; k++) { const r = name + 6 + k * 12; if (b.readUInt16BE(r + 6) === 4) { title = b.toString("latin1", so + b.readUInt16BE(r + 10), so + b.readUInt16BE(r + 10) + b.readUInt16BE(r + 8)).replace(/\0/g, ""); break; } } faces.push([e, title]); i += e - 1; }
console.log("\nfonts", MB(faces.reduce((s, f) => s + f[0], 0))); faces.sort((x, y) => y[0] - x[0]).forEach(([l, n]) => console.log(MB(l), n));
