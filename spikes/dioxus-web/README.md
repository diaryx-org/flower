# The Reflow and Pages views in the DOM

Whether flower on the web could be drawn by the browser, through dioxus-web,
rather than by Blitz into a canvas (`apps/flower-web`). The Reflow view is
what a document opens in and is written in, so it is what had to work.

It does. `flower-doc-editor` and `flower-pages` are used as they are, with no
change to either; the host is `src/app.rs`, `src/field.rs` (the app's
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

## Size

`node size.mjs` says where the bytes are. The `web` profile, in MB, `brotli -q 9`:

| | canvas (2026-12-11) | DOM, as built | DOM, its fonts once |
|---|---|---|---|
| wasm | 49.9 | 45.4 | 35.7 |
| of it, code | 32.4 | 18.7 | 18.7 |
| compressed | 16.3 | 13.2 | 13.2 |
| of it, code | 7.5 | | 4.6 |

The canvas build also has the whole app in it, so not all of the difference
is Blitz's.

- **Typst's fonts are in it twice**, 9.7 MB. twig-export calls
  `typst_kit::fonts::embedded()` in two places (`typst_world::fonts`,
  `Typesetter::with_fonts`) and each was compiled with a copy of them. Called
  from one `#[inline(never)]` function, tried on a copy of twig-export, they
  are there once. Brotli finds the second copy, so the download is the same;
  what it costs is memory, and unpacking. The canvas build of 2026-12-11 has
  them once.
- **The rest is mostly not a renderer's.** Compressed, the one copy of the
  fonts is 4.6 of the 13.2: New Computer Modern Math 1.8, New Computer Modern
  1.3, Libertinus 1.1, DejaVu Sans Mono 0.4. The page fetches the last two
  again as files, 0.9, for the Source view.
- Uncompressed, the largest of the code: Typst's library 4.4, Mermaid's
  renderer 2.2. Of the data: two versions of two-face, each with its own
  syntax definitions, 0.9 and 1.0 (Typst's and flower-doc's); hyphenation, 0.9.

## What it does not answer

- Safari and a phone: WebKit here is Playwright's on Linux. A finger was not
  tried, nor a phone's keyboard. The field is empty in the Reflow and Pages
  views, since the editor gives it no text around the caret while it is not
  drawn (`Editor::ime_area`, `around: None`), so an autocorrection has no
  word to replace, and a screen reader no document to read. That is so of the
  canvas app as well.
- A screen reader and the browser's find see pictures. The glyphs' text and
  places are in `Geometry`, for a layer of text over the pieces.
- Pictures in a document (the demo's leaf is its alt text), files, the data
  editor and the app's own chrome. unit runs on dioxus-web already (its
  gallery); the app's shell (`apps/flower/src/app.rs`, `page.rs`) is built on
  Blitz's event loop, and is where the work of a port would be.
- The Source view works, and parley's line breaks looked right in the page's
  own faces. Whether a click there lands on the right letter was not checked.
