//! Flower on Dioxus: the flower-doc-editor editor ([`flower_doc_editor`]) in a document
//! app that is Rust from `main` up, for every platform Dioxus's native
//! renderer reaches: the Mac's `Flower.app`, Linux, iOS and a browser tab.
//!
//! ```sh
//! cargo xtask mac                       # Flower.app, on a copy of the sample
//! cargo run -p flower-app -- corpus/document.md
//! ```
//!
//! Each window is a Dioxus page, drawn by Blitz on wgpu, and the same on
//! every platform: a document's toolbar, editor and status line ([`page`],
//! [`toolbar`]), its context menu and Link prompt ([`context`]), and the
//! Settings window ([`prefs`]) — their menus and dialogs
//! [`unit`](mod@unit)'s, drawn in the page. What a platform does its own way
//! is [`platform`]'s: the document system, the menu bar, the spelling
//! checker, Look Up, the clipboard and the print panel.
//!
//! A window holds a document — Markdown, Djot or HTML, under
//! flower-doc-editor's caret — or a data file — JSON, YAML, TOML, ZON or
//! figl, read as a tree by flower-data-editor ([`data`]). Which is the
//! file's extension's to say.
//!
//! - [`app`]: the event loop's handler — what dioxus-native's `launch` does
//!   for one window, done for as many as there are documents open.
//! - [`menus`]: every menu, as data; [`commands`]: what each item does, and
//!   whether it can.
//! - [`pdf`]: Export as PDF and Print, set by twig-export; the same pages
//!   beside the editor, as it is edited, or in its place, edited on the
//!   page, are flower-pages's ([`flower_pages`]), which [`pages`] hosts.
//!   [`templates`]: installing more templates to set them in; `typeset`:
//!   where one not twig-export's own is set, in another process.
//!
//! In a browser tab the app is this library too: `platform/web` is the tab's
//! platform, and the page (`apps/flower-web`) starts it with `start`.
//!
//! `FLOWER_TRACE=1` logs keys, pointer events and repaint timings to stderr;
//! `FLOWER_OUTLINE=1` outlines every visual line and run.

// The shared code serves the Mac's platform, which has more to it — the
// menu bar, the spelling checker, Look Up, the document system's Revert —
// than Linux's and Windows' does yet. Off the Mac, what only it reaches is
// unused; the Mac's build, which reaches all of it, keeps the lint.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(not(target_arch = "wasm32"))]
mod access;
mod app;
mod commands;
mod context;
mod data;
#[cfg(all(any(debug_assertions, feature = "drive"), not(target_arch = "wasm32")))]
mod drive;
mod front;
mod guard;
mod head;
#[cfg(test)]
mod headless;
mod insert;
mod menus;
#[cfg(test)]
mod offscreen;
mod page;
mod pages;
mod panels;
mod pdf;
mod platform;
mod prefs;
#[cfg(not(all(target_arch = "wasm32", feature = "dom")))]
mod renderer;
mod settings;
#[cfg(test)]
mod sheet;
mod shell;
mod templates;
mod text;
mod toolbar;
#[cfg(not(target_arch = "wasm32"))]
mod typeset;

#[cfg(target_arch = "wasm32")]
pub use platform::start_in_page as start;

/// The package's directory in a checkout, for what a run from one reads out
/// of it (the sample, a test's pictures): cargo's
/// `CARGO_MANIFEST_DIR` as the process has it, not as the compiler did, so
/// the binary names no checkout and one build serves them all. Without it,
/// where the process runs: a test's working directory is its package's.
pub(crate) fn manifest_dir() -> std::path::PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// The app, run from its binary.
#[cfg(not(target_arch = "wasm32"))]
pub fn main() {
    // Run again as a typesetter, for a template not twig-export's own
    // (`typeset.rs`): no window, a request a line on stdin, set here.
    let serving = std::env::args().nth(1).as_deref() == Some("--typeset");
    // What every window's pages are set with: the templates installed, and,
    // but in the typesetter, the typesetter for those not twig-export's.
    let setup = flower_pages::Setup {
        packages: Some(templates::packages()),
        installed: Some(std::sync::Arc::new(templates::installed)),
        data: Some(templates::folder()),
        elsewhere: (!serving).then(|| {
            std::sync::Arc::new(typeset::Sandbox) as std::sync::Arc<dyn flower_pages::Elsewhere>
        }),
        ..Default::default()
    };
    // The first setup, so taken.
    let _ = flower_pages::set_up(setup);
    if serving {
        typeset::serve();
        return;
    }
    app::run();
}
