//! Flower in a browser tab: the app (`apps/flower`), whose platform there is
//! its `platform/web`, started by the page (`index.html`) with the faces it
//! fetched. The app is a library; this is the binary a page loads.
//!
//! A binary rather than a library because the splitter (`cargo xtask web
//! --split`) hangs everything the page's glue reaches off `main`, which only
//! a binary has; the page itself starts the app by calling `start`, so
//! `main` has nothing to do.
//!
//! There is nothing to build off the web.

/// What a first visit opens on, and Open Sample Document shows.
#[cfg(target_arch = "wasm32")]
const DEMO: &str = include_str!("../demo.md");

/// Start the app, with the font files `index.html` fetched, in order: the
/// body's face first.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start(fonts: Vec<js_sys::Uint8Array>) {
    flower_app::start(fonts.iter().map(|f| f.to_vec()).collect(), DEMO.into());
}

fn main() {}
