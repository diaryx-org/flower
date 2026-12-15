//! Flower in a browser tab: the app (`apps/flower`), whose platform there is
//! its `platform/web`, started by the page (`index.html`) with the faces it
//! fetched. The app is a library; this is the binary a page loads.
//!
//! A binary rather than a library because the splitter (`cargo xtask web
//! --split`) hangs everything the page's glue reaches off `main`, which only
//! a binary has; the page itself starts the app by calling `start`, so
//! `main` has nothing to do.
//!
//! Off the web it writes the page's fonts ([`fonts`]), into the folder it is
//! given.

#[cfg(not(target_arch = "wasm32"))]
mod fonts;

/// What a first visit opens on, and Open Sample Document shows.
#[cfg(target_arch = "wasm32")]
const DEMO: &str = include_str!("../demo.md");

/// Start the app, with the font files `index.html` fetched and their names,
/// the body's face first; the catalogue of every font; and the URL their
/// files are under.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start(
    names: Vec<String>,
    fonts: Vec<js_sys::Uint8Array>,
    catalog: &str,
    at: String,
) -> Result<(), String> {
    let shelf = flower_pages::fonts::Shelf::new(catalog).map_err(|e| format!("{e:#}"))?;
    let fonts = names.into_iter().zip(fonts.iter().map(|f| f.to_vec()));
    flower_app::start(fonts.collect(), shelf, at, DEMO.into());
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    let dir = std::env::args_os().nth(1);
    fonts::write(
        dir.expect("usage: flower_web <folder for the fonts>")
            .as_ref(),
    )
}
