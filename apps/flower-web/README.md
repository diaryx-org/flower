# Flower in a browser

The app (`apps/flower`) in a browser tab: compiled to
`wasm32-unknown-unknown`, laid out and drawn by Blitz into a canvas. It is
the app a window on the Mac or on Linux holds — the toolbar and its menus, a
document under the caret in its Reflow, Pages and Source views, its
frontmatter and a data file under the tree editor, Settings, Export as PDF
— with what a browser has in a desktop's place: the app's `platform/web`.
This crate is the binary the page loads, which starts the app with the
faces the page fetched, and the page's own files; a first visit opens on
`demo.md`.

```sh
cargo xtask web --serve 8000     # then open http://localhost:8000
```

The page is `index.html`, `pkg/` (the wasm, its plugins and the fonts),
`fonts/` (the fonts' licences) and `media/` (the demo's picture); serve all
four. The first
build installs `wasm-bindgen`, at the
version the lockfile names, into the workspace's `target/tools`.

`cargo xtask web --quick` builds without the fat LTO, in about a minute
rather than five: for trying a change, not for serving.

## Where it is served

<https://flower.diaryx.org/>, by the Cloudflare Worker `flower-web`
(`wrangler.jsonc`), which is those four as static assets and no script.
What it serves is the page the browser draws itself (`--dom`, below).
A pushed `v*` tag deploys it from Tangled's spindle
(`.tangled/workflows/site.yml`), as does starting that workflow by hand;
`scripts/web-deploy.sh` is the deploy, and runs here too, with wrangler's
login. `NO_DEPLOY=1` builds `target/site` and stops.

## Size

The wasm that is served, `--dom`'s, is 11.3 MB, 3.4 MB with brotli
(`brotli -q 9`), and the app's six faces another 1.2 MB, fetched in parallel
with it. Measured on 2026-12-30, built by LLVM, as what is served is. The
canvas's is 21.0 MB, 6.5 with brotli, built by Forge's backend. How the
canvas's got there:

| | MB | with brotli |
|---|---|---|
| with Typst's fonts in it (2026-12-11) | 49.9 | 16.3 |
| its fonts fetched | 41.1 | 11.9 |
| and its grammars and hyphenation patterns | 38.1 | 9.4 |
| built for size, its formulas and diagrams plugins | 25.8 | 7.3 |
| and without Typst's reference documentation (2026-12-15) | 25.3 | 7.1 |
| the same, as the app had grown (2026-12-30) | 27.5 | 8.4 |
| what writes a PDF a plugin | 25.1 | 7.8 |
| and without the rest of Typst that its templates never name | 23.4 | 7.1 |
| and with SIMD instructions, and no TIFF decoder | 22.6 | 6.9 |
| the page's own pictures decoded and scaled by the browser | 22.1 | 6.8 |
| what highlights code a plugin, and a smaller `regex` | 21.0 | 6.5 |

The least it could be, drawn this way, is about 12 MB, 3.6 with brotli: a
counter with two buttons in Blitz, in the same profile.

What a visitor downloads is more: Cloudflare compresses it as `brotli -q 4`
or so does, which makes 3.8 MB of `--dom`'s and 7.5 of the canvas's.

A static asset on Cloudflare may be 25 MiB. The wasm is within that, so it is
served whole, and the browser compiles it as it arrives. The deploy cuts a
larger one into parts of 20 MiB (`scripts/web-deploy.sh`), which the page
fetches side by side and puts together again (`index.html`).

- **Built for size** (`opt-level = "s"`), but for the engine, what lays out
  and draws every frame, which stays at 3 (the root `Cargo.toml`'s
  `[profile.web]`).
- **Plugins**: what sets formulas and what draws Mermaid diagrams are each a
  wasm module of its own, `pkg/plugins/`, fetched when a document first wants
  one drawn (`crates/flower-plugin`): 3 MB each, 1.0 and 0.9 with brotli.
  Until it is here a diagram is its code and a formula its TeX, and then the
  pages are set again; a PDF waits thirty seconds for it, and is not written
  without it.
- **What writes a PDF** is a plugin too (`crates/flower-pdf`), fetched by the
  first Export as PDF: 10.6 MB, 3.2 with brotli. It has a Typst of its own to
  lay the document out again, and is handed the fonts the page has. It may
  answer with one more it wants, for the words inside an SVG.
- **What highlights code** is one as well (`crates/flower-highlight`), for
  Typst and the editor both: 1.5 MB, 0.5 with brotli, fetched with the
  grammars it runs on.
- **Pictures are the browser's**: the app and its Typst read a picture's size
  and no more (`media.rs`, the Typst fork's `decode-images`), and a photo
  larger than a screen draws is scaled by the browser before its pages are set
  (`crates/flower-pages/src/shown.rs`). Blitz still has its own decoders, to
  draw them in the canvas.
- **Typst without what the page cannot reach**: its math (flower draws its
  own), HTML export, data loaders and CMYK profile, and Unicode in a `regex`, by the features
  flower-pages takes twig-export with. A template from Typst Universe may want
  them, but a browser can install none.
- **SIMD**: `cargo xtask web` compiles for wasm's SIMD instructions, which
  every browser with WebGPU has.
- **Built by LLVM**: `cargo xtask web`, or `forge --llvm xtask web`. Forge's
  own backend, which `forge xtask web` uses, makes a larger wasm, of `--dom`
  12.0 MB and not 11.3, 3.9 with brotli and not 3.4, that starts no quicker.
- **Stripped**: names and DWARF
  go once wasm-bindgen is done; they were 3.7 MB of the wasm.
- **Fonts**: fetched by the page, not compiled in, so they stay cached when
  the wasm changes. The app's six faces come beside the wasm; any other of
  Typst's seventeen the first time a document asks for it, by `catalog.json`
  (`crates/flower-pages/src/fonts.rs`): the demo's bold ⌘ fetches New Computer
  Modern Math's bold, 0.7 MB. The pages wait two seconds for one, then are
  set without it and again when it comes; a PDF waits thirty, and is not
  written without it. `cargo xtask web` writes the files, from the Typst the
  wasm is built with.
- **Grammars, hyphenation patterns and line breaking models**: files in `pkg/fonts/` too, fetched in
  the same way. Code in a language the grammars have fetches all of them,
  `syntaxes.bin`, 0.9 MB, once for Typst and the editor both, and the editor
  draws it plain until then; other code, and a diagram, fetch nothing.
  Justified text, as the Pages view's is, fetches its language's patterns:
  22 KB for English, 151 for German. Burmese, Khmer, Lao and Thai, which put
  no space between words, fetch the models their lines are broken by, 0.3 MB.
- **No `wasm-opt`**: `-Oz` saved 1.7 MB before compression and added 0.1 MB
  after it, for a minute a build.

What is left is mostly what the first page needs: Typst, and the engine
(Stylo, Blitz, parley, Vello and wgpu). The image decoders (0.7 MB) and ICU's
data are Blitz's dependencies, which a host cannot turn off.

## Why Blitz in a canvas, and not the DOM

The editor shapes and places every run of text itself, with parley
(`text.rs`), and moves the caret and hit-tests through those layouts
(`motion.rs`). In the DOM, through dioxus-web, the browser would shape the
text and parley's measurements would not match what it drew; the editor's
keys, input method and pointer code (`keys.rs`, `dispatch.rs`, `ime.rs`) read
winit's events, which dioxus-web does not have. Through Blitz, the widget
builds for wasm32 with one change (`clock.rs`: no `std::time::Instant` and no
tokio timer in a browser), and measures and draws with one engine, as on the
Mac. And the app around it is drawn by the same engine, so a tab has the
app's own toolbar, menus and dialogs, not another set written for the DOM.

What the canvas costs is what the browser does for a text field and does not
do for a canvas: its input method, its accessibility tree, its find, and the
clipboard's paste event. The page gets the first and the last back by
keeping a text field of its own beside the caret (the app's
`platform/web/field.rs`); the list below says where the rest stand.

## Drawn by the browser (`--dom`)

`cargo xtask web --dom` builds the same app drawn another way: by the browser
itself, through dioxus-web, each window an element of the page. It is what
is deployed. The editor, the pages, the toolbar, the menus, the
dialogs, Settings and the data editor are the canvas's, unchanged; what
differs is the loop that runs the windows (`apps/flower/src/app/dom.rs` in
place of `app/blitz.rs`) and how the browser's pointer reaches them
(`platform/web/events.rs`). It needs no WebGPU, so it runs where the canvas
cannot, and its wasm is 11.3 MB, 3.4 with brotli (`brotli -q 9`, 2026-12-30).

`tests/dom.mjs` tries it in Playwright's Chromium, Firefox and WebKit, its
head saying how: typing, the toolbar, the Link dialog, the right-press menu,
Settings, the dark appearance, opening and saving, a PDF, a dropped picture, a
data file, a finger's tap and scroll, and that a press in the Source view lands
on its letter. The gate only lints it.

That last was worth trying: the Source view's text is the browser's, and the
app measures it with parley. They agree with the page's own faces and
`text-rendering: geometricPrecision` (`index.html`), without which Chromium on
Linux rounds each letter's width to a pixel.

Not done yet:

- **Safari and a phone**, by hand: WebKit here is Playwright's, on Linux, and
  no phone's keyboard has been tried.
- **Text to read**: the Reflow and Pages views are pictures, so a screen
  reader and the browser's find see nothing in them, and the hidden field is
  empty there, so an autocorrection has no word to replace. All of that is so
  of the canvas too.

## What works

The editor, tried in Chrome on a Mac; the app around it, in a headless
Chromium on Linux, driven through its DevTools protocol:

- The app's toolbar, as a window off the Mac has it: File ▾, the paragraph's
  style, **B** *I* U, Format ▾, Lists ▾, Insert ▾, Undo and Redo, the views
  and Aa ▾. A menu shows each command's key as the keyboard the browser
  runs on has it.
- The Reflow and Pages views, and the pages beside the source: the document
  set by Typst in the tab, on its one thread, a turn after the edit they
  are set for is drawn. Export as PDF sets the PDF there too, and downloads
  it.
- A data file — JSON, YAML, TOML, ZON or figl — under the tree editor, and a
  document's frontmatter in the document's place.
- One document a tab: New, Open and Open Sample Document put a document in
  the place of the one shown, and ask first if that would lose changes no
  file holds.
- Settings, as a panel over the page; the choices are kept in
  `localStorage`. A press beside the panel closes it.

- Typing and Return, and the key chords: ⌘ on a Mac, iPhone or iPad, Ctrl
  elsewhere, read from the browser (`input.rs`). ⌘B, ⌘I, ⌘Z, ⌘C and ⌘V
  tried. A chord the editor does not take (⌘R, ⌘L) is the browser's.
- The input method, through a hidden text field that keeps the focus and
  follows the caret (`platform/web/field.rs`): its keys, its `beforeinput` and its
  composition events become the editor's keys and winit's `Ime` events. A
  dead key, a composition (Japanese, tried through Chrome's DevTools
  protocol), an autocorrection that replaces the word behind the caret, and
  a phone keyboard's deletes and undo, which arrive as `beforeinput` alone.
  The field holds the document's text as shown — the words without their
  markup — forty lines either side of the caret, with the selection over
  it, for a keyboard's suggestions to read.
- The mouse: a click places the caret, a double-click selects a word; the
  wheel scrolls.
- Headings, lists, quotes, tables, code with highlighting, footnotes,
  formulas, and Mermaid diagrams with their labels.
- The page's own faces (`pkg/fonts/`; their licences are in `fonts/`): Libertinus
  Serif for the body and DejaVu Sans Mono for code. A browser shows no system
  fonts to Blitz, so the same files go to parley, to Blitz's font collection
  and to SVG text (`blitz_dom::add_svg_fonts`, on the Blitz fork's `leaf`).
- The clipboard, through the field's `copy`, `cut` and `paste` events,
  which carry both flavours without asking permission: a copy puts the
  source and its HTML on the system's clipboard, and a paste from another
  page or app brings its HTML in as formatting (⇧⌘V, its text alone).

- Pictures, which the page loads itself, since the editor's way — reading
  the file from disk — has no disk to read (`platform/web/pictures.rs`,
  through the widget's `Host::picture`): a path relative to the page (the demo's
  `media/leaf.svg`), a `data:` URI, or a web address that allows it (CORS).
- Dropping: text and HTML from another page or app go in where they land,
  as a paste would, and a picture file goes in as a picture on its own
  line, kept in the page's memory under its file name.

- Opening and saving (`platform/web/document.rs`). The page keeps the
  document in `localStorage` as it changes and opens on it next time
  (`?demo` opens the demo instead). Save writes it to a file through the
  browser's save picker, and to the same file after; where there is no
  picker (Safari, Firefox) it downloads it. Save As asks again. Open, or a
  file dropped on the page, opens Markdown, Djot, HTML, AsciiDoc or XML, or
  a data file, by its extension. The pickers tried in Chromium through
  stand-ins, since a headless browser shows none.

- A finger: a tap places the caret, and on a link or footnote follows it
  (`motion.rs`, in the widget); a drag scrolls, the pages (the app's
  `Page::finger`) as the source under them (the widget's `touch.rs`), and
  leaves what it scrolled moving; two fingers pinch the pages, in the Pages
  view. The toolbar is drawn at a finger's sizes where the pointer is one
  (`pointer: coarse`), and slides sideways under it where the window is too
  narrow for its tools. A phone's keyboard is raised by a tap on the
  document and by nothing else (the app's `platform/web/touch.rs`): a
  scroll does not raise it, and leaves it up where it is. A long press takes
  the word under it and opens the menu a right-click does (Cut, Copy,
  Paste), as does a tap on the selection or on the caret, and letting go
  of one of the selection's handles (the widget's `set_touch_menu`), which
  the pages draw at its ends and a finger drags. A second tap on a
  selection, once its menu has been shown, places the caret: with
  everything selected there is nowhere else to tap. Under a finger there is
  no caret until a tap on the document has raised the keyboard, nor once it
  is put away (the widget's `set_idle`); a document only to be read has none. The menu opens under what
  it is for, or over it where there is no room under. While a menu or a
  dialog is open a finger is its alone, and scrolls nothing behind it. The keyboard on an
  iPhone, by hand; the rest with Chrome's touch emulation.
- A keyboard that covers the page rather than shortening it (Safari's):
  unit-native reads how much of the canvas's foot it covers, and the app lays out above the keyboard and follows the
  caret there. The canvas keeps its size: resized, it showed its last frame
  squeezed until the next was drawn.
  `?UNIT_KEYBOARD=N` pretends one. Not yet seen on a phone.
- `?trace` in the address writes the editor's trace (`FLOWER_TRACE`, on a
  desktop) to the console.
- The editor's own find bar (⌘F), in the browser's find's place.
- The dark appearance, following the system's as it changes
  (`prefers-color-scheme`, which winit reports as the window's theme).

Not tried yet: Firefox, a tablet, a keyboard of keys beside a screen that is
touched, and a document long enough to test how fast it scrolls.

## What does not work yet

- **Installing a template.** A tab has twig-export's own templates and
  nowhere to keep another, nor another process to set one in.
- **The Settings' faces.** The text is drawn in the faces the page brings,
  whichever is chosen: a browser shows Blitz no system font to choose.
- **A long document's pages.** Typst sets them on the tab's one thread,
  which draws nothing else meanwhile; a window sets them on another.
- **Insert ▸ Image… and a dropped file** are ported with the rest and not
  tried: each needs a file from a chooser or a drag, and the headless
  browser gives neither.

- **A real phone's keyboard, dictation, and Safari's and Firefox's input
  methods**: the field's events are the standard ones, but only Chrome's
  have been tried. A keyboard that moves the caret itself (iOS's spacebar
  trackpad) moves the field's, which the document follows only at the next
  input.
- **WebGL.** Only WebGPU draws; where a browser has no WebGPU adapter, the
  page says so. Three things stand between the hybrid renderer and WebGL 2:
  wgpu takes WebGPU whenever `navigator.gpu` exists, even with no adapter
  behind it, and never tries GL; the renderer asks for WebGPU's limits,
  which WebGL refuses; and `anyrender_vello_hybrid` 0.11 asks for a
  `Bgra8Unorm` surface off Android, which wgpu's WebGL backend does not
  offer. The last is a change to the vendored renderer in the Blitz fork's
  `patches/`.
- **Accessibility, beyond the text.** AccessKit has no web adapter, so the
  document's structure (headings, lists, links) reaches a screen reader
  as nothing more than its text: what it reads is the field, which holds
  the text as shown around the caret and moves its selection with the
  caret, as the Mac's text area does through AccessKit (`access.rs`). Not
  yet tried with a screen reader.
- **A picture on another site that does not allow CORS.** A canvas can show
  only what the page may read, so such a picture is the editor's chip with
  its alt text.
- **Pictures dropped on the page outlive it only in a saved file's
  links:** they are kept in memory, so a reload draws them as chips.
- **Colour emoji, and scripts the bundled faces lack.** Libertinus and
  DejaVu cover Latin, Greek and Cyrillic; Chinese, Japanese, Korean and
  emoji draw as boxes. A browser shows Blitz no system font, so each would
  be a face the page fetches.
