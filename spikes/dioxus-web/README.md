# The Reflow and Pages views in the DOM

Whether flower on the web could be drawn by the browser, through dioxus-web,
rather than by Blitz into a canvas (`apps/flower-web`). The Reflow view is
what a document opens in and is written in, so it is what had to work.

It does. `flower-doc-editor` and `flower-pages` are used as the canvas app uses
them, with no change for the DOM; the host is `src/app.rs`, `src/field.rs` (the app's
`platform/web/field.rs`, cut down) and `src/window.rs`.

```sh
./build.sh            # or `./build.sh web`, the profile a page is served from
python3 -m http.server -d target/site 8000
```

`?long=10` is the demo ten times over, `?text=…` a document of your own.

## Why it needs so little

- The pages' view draws no text of its own: each block is an `<img>` of
  Typst's SVG, and the caret, the selection and a press go by Typst's glyphs
  (`geometry.rs`). A browser places those boxes as Blitz does, and never
  measures text.
- What the editor wants of a window is an `Arc<dyn Window>` in its context.
  `src/window.rs` is one that is a page, as blitz-tui's `TermWindow` is one
  that is a terminal.
- dioxus-native must still be compiled, for winit's types, and with a
  renderer named, or it stops with a `compile_error!`. The linker leaves all
  of it out: the wasm names no source file of Blitz, Stylo, Taffy, Vello or
  wgpu.

## What was tried

2026-12-15, headless, on Linux (aarch64), in Playwright's Chromium, Firefox
and WebKit (`try.mjs`, `flicker.mjs`), with the `web` profile:

- In all three: the three views; a click, a double click, a drag; typing,
  Return, undo, ↑ and End by Typst's lines; the toolbar's Bold; cut and paste
  with formatting kept.
- A Japanese composition, in Chromium alone: the others give a test no way to
  make one.
- **Flicker.** On video, the line typed in did not vanish while it was typed
  in, in four runs of each engine, but for 2 frames in one of Firefox's runs,
  which did not come back and were not explained. WebKit says the picture
  is not loaded for a frame after most keys (`naturalWidth` is 0) and goes on
  painting the old one.
- **From a key to its letter decoded**, the median and the 95th percentile,
  in ms. A test browser with no GPU, and one run: a rough guide. The canvas
  was not timed beside it, needing WebGPU.

  | | Chromium | Firefox | WebKit |
  |---|---|---|---|
  | the demo | 24, 37 | 28, 58 | 26, 64 |
  | the demo ten times over | 18, 34 | 33, 44 | 53, 142 |

- **A right press** opens a text field's menu, over the selected word, not a
  picture's "Copy Image": the hidden field is put under the pointer for it
  (`Field::under`). Its Paste asks for no permission. Its Select All is the
  field's, not the document's.

- **Fonts** (`fonts.mjs`), in all three: a document fetches the fonts it is
  set in and no others, each once; a slow one holds the page two seconds,
  typing is drawn without it, and the text is set again when it comes; one
  that fails is tried again until it can be had.
- **Grammars and hyphenation patterns** (`fonts.mjs`), in all three: code in
  Rust fetches the grammars once and is drawn in colours, in the Source view
  too, which is plain until they come; code in no language and a diagram fetch
  none. The Pages view fetches one language's patterns.

- **Plugins** (`plugins.mjs`), in all three: a diagram or a formula fetches the
  module that draws it, once, and prose and code fetch none; a slow one holds
  nothing up, the fence is its code until it comes and the diagram then; one
  that fails is tried again until it can be had.
- **`opt-level`** (2026-12-15), in Chromium and Firefox: at `s` the wasm is a
  fifth smaller and a key is drawn as soon as at 3, as near as a frame tells
  (25 to 30 ms at the median). At `z` it is a tenth smaller again, and up to
  5 ms slower in most runs.

## Size

`node size.mjs` says where the bytes are. The `web` profile, in MB, `brotli -q 9`:

(Built by Forge, whose wasm is larger than the LLVM the canvas app is shipped from.)

| | canvas | DOM |
|---|---|---|
| wasm, with Typst's fonts in it | 49.9 | 45.4 |
| compressed | 16.3 | 13.2 |
| wasm, its fonts fetched (2026-12-15) | 41.1 | 26.1 |
| compressed | 11.9 | 8.5 |
| and its grammars and hyphenation patterns fetched | 38.1 | 23.1 |
| compressed | 9.4 | 6.1 |
| and built for size, its formulas and diagrams plugins | 25.8 | 15.3 |
| compressed | 7.3 | 4.3 |

The canvas build also has the whole app in it, so not all of the difference
is Blitz's.

- **Typst's fonts are fetched as a document asks for them**
  (`crates/flower-pages/src/fonts.rs`). Prose takes 0.2 more, Libertinus's
  regular; bold, italic and code 0.2 each; a symbol only the maths font has,
  0.7. All seventeen are 5.6. They had been in this wasm twice, 9.7 a copy,
  since twig-export read them in two places.
- The Source view's six faces are fetched when it is first shown.
- Uncompressed, the largest of the code: Typst's library 4.4, Mermaid's
  renderer 2.2.
- The grammars had been in it twice, Typst's and flower-doc's, 0.9 and 1.0.
  They are one file, 0.9, fetched when a document has code in a language they
  know; the hyphenation patterns, 0.9, are a file a language.

## What it does not answer

- Safari and a phone: WebKit here is Playwright's on Linux. A finger was not
  tried, nor a phone's keyboard. The field is empty in the Reflow and Pages
  views, since the editor gives it no text around the caret while it is not
  drawn (`Editor::ime_area`, `around: None`), so an autocorrection has no
  word to replace, and a screen reader no document to read. That is so of the
  canvas app as well.
- A screen reader and the browser's find see pictures. The glyphs' text and
  places are in `Geometry`, for a layer of text over the pieces.
- Pictures, files, the data editor and the app's own chrome: since answered,
  by the app itself drawn in the DOM (`cargo xtask web --dom`,
  `apps/flower-web/README.md`), which is where the work goes on.
- The Source view works, and parley's line breaks looked right in the page's
  own faces. A click there landed a letter or two off late in a
  line, in Chromium on Linux alone, which rounds each letter's width to a
  pixel unless the page asks for `text-rendering: geometricPrecision`. The
  app's page does; this one does not.
