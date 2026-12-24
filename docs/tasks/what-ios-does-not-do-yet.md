---
title: What iOS does not do yet
part_of: '[Tasks](/docs/tasks/tasks.md)'
status: open
created: 2026-10-26
updated: 2026-12-24
---
# What iOS does not do yet

**Where.** `apps/flower/src/platform/ios`, `crates/flower-doc-editor`, and the
patched winit-uikit in the Blitz fork's `patches/`. `cargo xtask ios` builds
the app from Linux and installs it.

**So far.** One document on the screen, kept in the app's own Documents
folder, which the Files app shows; File ▸ Open lists it. The pasteboard, the
settings, a picture from the document picker, the page clear of the safe area
and of the keyboard. Written on Linux on 2026-12-24 and not yet run on a
device.

**What.** Flower for iOS was `archive/apps/leaf-editor` over LeafUI's UIKit
view, `archive/packages/leaf-swift/Sources/LeafUI/LeafTextViewiOS.swift`.
What it did that the Dioxus path does not, with where the archived code shows
how:

- **Text input.** A full `UITextInput`: marked text, a tokenizer, geometry,
  and `inputDelegate` notifications (`LeafTextViewiOS.swift`, its
  `UITextInput` sections and `LeafTokenizer`). The fork's winit-uikit has one now, over a mirror
  of the text the app hands it (`text_input::update`), as Diaryx does. Flower
  hands it none, so there is no autocorrect or dictation into the caret, and
  a composition arrives only as winit's `Ime` events (`ime.rs`).
- **Input traits.** Autocorrect, spell-check, smart quotes and dashes,
  autocapitalisation and the return key (`LeafTextViewiOS.swift`, near
  lines 762–823). Return arrives as `insertText("\n")`; check that the editor
  takes a committed `"\n"` as a new line.
- **Selection.** `UITextInteraction`'s loupe, long-press select, and the edit
  menu with flower's own items (`textInteraction`, `UIEditMenuInteraction`).
  The editor draws its own handles (`touch.rs`, `row.rs`) and gives hooks for
  a menu (`Editor::dragging_grip`, `drawn_rect_of`), which no host uses yet.
- **The keyboard.** The formatting row over the keyboard, the panel that
  replaces it, and the caret kept above it (`FormattingToolbar.swift`,
  `FormattingPanel.swift`, `ToolCatalogue.swift`, `inputAccessoryView` and
  `inputView`; the proposal "Keyboard panel"). The page ends at
  the keyboard's top (`platform/ios/screen.rs`); nothing puts the keyboard
  away.
- **VoiceOver.** Line numbers, line content and frames, and announcements
  (`LeafTextViewiOS.swift` near lines 2788–2877, `regionAnnounce`). The
  editor's AccessKit text area (`access.rs`) is not wired to an iOS host;
  `spikes/blitz-ios-a11y` is the start.
- **Writing Tools**, inline and in the panel (`WritingTools.swift`; the task
  "Writing Tools in the Apple views").
- **Zoom and type size.** Pinch zoom and Dynamic Type (`handlePinch`,
  `ZoomView.swift`, `Zoom.swift`, `traitCollectionDidChange`), and page
  sheets (`Sheets.swift`, `PageSetup.swift`).
- **Peeks and media.** Link and footnote cards on a tap, inline playback,
  and a picture dragged out (`LinkPeek.swift`, `FootnotePeek.swift`,
  `MediaPlayback.swift`, `AudioStrip.swift`, `PictureDrag.swift`).
- **The system's appearance.** winit-uikit does not say whether the system is
  dark, so the System appearance is light; Settings' Dark is dark.
- **Templates.** One not Flower's own is set in another process, which iOS
  does not allow, so none can be installed.
- **On its side.** An iPhone is upright only, since the page does not keep
  clear of a notch beside it.
- **The app.** The document browser (`DocumentGroup`), the document types,
  the date chip, the embed card and the Mermaid fence
  (`archive/apps/leaf-editor/App/*.swift`, `project.yml`).

The system find panel (`UIFindInteraction`) is not on the list: the editor's
own find bar does the same job.

**Done when.** Each is done in the Dioxus app on iOS or deliberately left
out, with this list updated as they go.
